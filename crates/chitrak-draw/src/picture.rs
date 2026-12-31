//! Photos and SVG drawings.
use std::io::Cursor;
use std::sync::Arc;

use usvg::roxmltree;
use usvg::tiny_skia_path::PathSegment;
use vello_cpu::kurbo::{Affine, BezPath, Cap, Join, Rect, Shape, Stroke};
use vello_cpu::peniko::color::{AlphaColor, Srgb};
use vello_cpu::peniko::{
    BlendMode, Brush, ColorStop, Compose, Extend, Fill, Gradient, ImageBrush, ImageQuality,
    ImageSampler, Mix,
};
use vello_cpu::{ImageSource, Mask, PaintType, Pixmap, RenderContext, Resources};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const MAX_SIDE: u32 = 16_384;

pub enum Picture {
    /// The photo, and copies that are each half the size of the one before.
    Photo(Vec<Arc<Pixmap>>),
    Drawing(Box<usvg::Tree>),
}

/// What is wrong and how to fix it.
pub type Problem = (String, String);

/// The width and height that an SVG file asks for.
pub fn svg_size(data: &[u8]) -> Result<[f64; 2], Problem> {
    let size = drawing(data)?.size();
    Ok([f64::from(size.width()), f64::from(size.height())])
}

/// The width and height of a PNG, JPEG or SVG file, if it is one.
pub fn picture_size(data: &[u8]) -> Option<[f64; 2]> {
    let mut room = 1 << 30;
    Picture::new(data, &mut room).ok().map(|p| p.size())
}

fn unusable(what: impl std::fmt::Display) -> Problem {
    (
        format!("cannot be opened: {what}"),
        "Use a PNG, JPEG or SVG file that opens in other programs".into(),
    )
}

impl Picture {
    /// `room` is how many bytes of pixels may still be decoded.
    pub fn new(data: &[u8], room: &mut u64) -> Result<Picture, Problem> {
        let start = data
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .map_or(data, |i| &data[i..]);
        let photo = if data.starts_with(b"\x89PNG") {
            let mut decoder = png::Decoder::new(Cursor::new(data));
            let info = decoder.read_header_info().map_err(unusable)?;
            reserve(info.width, info.height, room)?;
            Pixmap::from_png(Cursor::new(data)).map_err(unusable)?
        } else if data.starts_with(&[0xFF, 0xD8]) {
            jpeg(data, room)?
        } else if start.starts_with(b"<") || start.starts_with(b"\xEF\xBB\xBF<") {
            return drawing(data).map(|t| Picture::Drawing(Box::new(t)));
        } else {
            return Err((
                "is not a PNG, JPEG or SVG file".into(),
                "Save the picture as PNG, JPEG or SVG".into(),
            ));
        };
        let mut sizes = vec![Arc::new(photo)];
        while let Some(half) = half(&sizes[sizes.len() - 1]) {
            sizes.push(Arc::new(half));
        }
        Ok(Picture::Photo(sizes))
    }

    pub fn size(&self) -> [f64; 2] {
        match self {
            Picture::Photo(sizes) => [f64::from(sizes[0].width()), f64::from(sizes[0].height())],
            Picture::Drawing(t) => [f64::from(t.size().width()), f64::from(t.size().height())],
        }
    }

    /// Draws the picture into `area`, cut by `edge`. `to_screen` is the transform of the object.
    pub fn draw(&self, c: &mut RenderContext, to_screen: Affine, area: Rect, edge: &BezPath) {
        let [w, h] = self.size();
        let place = Affine::translate(area.origin().to_vec2())
            * Affine::scale_non_uniform(area.width() / w, area.height() / h);
        match self {
            Picture::Photo(sizes) => {
                // Take the smallest copy that still has a pixel for every pixel on screen.
                let shrink = (to_screen * place)
                    .determinant()
                    .abs()
                    .sqrt()
                    .max(1e-9)
                    .recip();
                let level = (shrink.log2().floor().max(0.0) as usize).min(sizes.len() - 1);
                let photo = &sizes[level];
                // Enlarged photos need the smoother filter, or their pixels show as squares.
                let quality = if shrink < 1.0 {
                    ImageQuality::High
                } else {
                    ImageQuality::Medium
                };
                let step = Affine::scale_non_uniform(
                    w / f64::from(photo.width()),
                    h / f64::from(photo.height()),
                );
                c.set_transform(to_screen);
                // Beyond its own area the photo would repeat its last pixels.
                let inner = area.inflate(1e-6, 1e-6);
                let bounds = edge.bounding_box();
                let cut = inner.union(bounds) != inner;
                if cut {
                    c.push_clip_layer(&area.to_path(0.1));
                }
                c.set_paint_transform(place * step);
                let sampler = ImageSampler::new()
                    .with_extend(Extend::Pad)
                    .with_quality(quality);
                c.set_paint(PaintType::Image(ImageBrush {
                    image: ImageSource::Pixmap(photo.clone()),
                    sampler,
                }));
                c.fill_path(edge);
                c.reset_paint_transform();
                if cut {
                    c.pop_layer();
                }
            }
            Picture::Drawing(tree) => {
                c.set_transform(to_screen);
                c.push_clip_layer(edge);
                // An SVG is cut at its own frame too.
                c.push_clip_layer(&area.to_path(0.1));
                group(c, tree.root(), to_screen * place);
                c.pop_layer();
                c.pop_layer();
            }
        }
    }
}

fn reserve(w: u32, h: u32, room: &mut u64) -> Result<(), Problem> {
    let bytes = u64::from(w) * u64::from(h) * 4;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err((
            format!("is {w}x{h} pixels"),
            format!("Use a picture with sides up to {MAX_SIDE} pixels"),
        ));
    }
    *room = room.checked_sub(bytes).ok_or_else(|| {
        (
            "does not fit: the pictures of this scene need more than 2 GB".to_string(),
            "Use fewer or smaller pictures".to_string(),
        )
    })?;
    Ok(())
}

fn jpeg(data: &[u8], room: &mut u64) -> Result<Pixmap, Problem> {
    let options = DecoderOptions::new_safe()
        .set_max_width(MAX_SIDE as usize)
        .set_max_height(MAX_SIDE as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(data), options);
    decoder.decode_headers().map_err(unusable)?;
    let info = decoder.info().ok_or_else(|| unusable("it has no size"))?;
    let (w, h) = (info.width, info.height);
    reserve(w.into(), h.into(), room)?;
    // The decoder paints what is missing grey. A complete file has an end after its last part.
    let last = data.windows(2).rposition(|w| w == [0xFF, 0xDA]);
    let rest = &data[last.unwrap_or(0)..];
    if !rest.windows(2).any(|w| w == [0xFF, 0xD9]) {
        return Err(unusable("it is incomplete"));
    }
    let pixels = decoder.decode().map_err(unusable)?;
    let mut photo = Pixmap::new(w, h);
    if pixels.len() != photo.data_as_u8_slice().len() {
        return Err(unusable("it is incomplete"));
    }
    photo.data_as_u8_slice_mut().copy_from_slice(&pixels);
    photo.set_may_have_transparency(false);
    Ok(photo)
}

fn half(p: &Pixmap) -> Option<Pixmap> {
    let (w, h) = (p.width(), p.height());
    if w <= 1 && h <= 1 {
        return None;
    }
    let mut out = Pixmap::new(w.div_ceil(2), h.div_ceil(2));
    let (stride, from) = (usize::from(w), p.data_as_u8_slice());
    let columns = usize::from(out.width());
    for (i, pixel) in out
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (i % columns * 2, i / columns * 2);
        let (x2, y2) = ((x + 1).min(stride - 1), (y + 1).min(usize::from(h) - 1));
        for (k, v) in pixel.iter_mut().enumerate() {
            let sum: u32 = [(x, y), (x2, y), (x, y2), (x2, y2)]
                .iter()
                .map(|(x, y)| u32::from(from[(y * stride + x) * 4 + k]))
                .sum();
            *v = ((sum + 2) / 4) as u8;
        }
    }
    out.set_may_have_transparency(p.may_have_transparency());
    Some(out)
}

fn drawing(data: &[u8]) -> Result<usvg::Tree, Problem> {
    let text = std::str::from_utf8(data).map_err(unusable)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options).map_err(unusable)?;
    // Scripts are never run. Anything else that would be left out is an error.
    for node in document.descendants().filter(|n| n.is_element()) {
        let name = node.tag_name().name();
        if let Some(fix) = match name {
            "text" => Some("In your drawing program, convert the text to paths and save again"),
            "image" => Some("Take the picture out of the SVG and add it to the scene as an image"),
            "foreignObject" | "filter" | "animate" | "animateTransform" | "set" => {
                Some("In your drawing program, flatten or expand it to plain shapes and save again")
            }
            _ => None,
        } {
            return Err((
                format!("uses an SVG feature that is not supported yet: {name}"),
                fix.into(),
            ));
        }
    }
    crate::limits::drawing(&document)?;
    let options = usvg::Options {
        resources_dir: None,
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&document, &options, &usvg::Resolvers::default())
        .map_err(unusable)?;
    if tree
        .masks()
        .iter()
        .any(|m| m.color_interpolation() == usvg::ColorInterpolation::LinearRGB)
    {
        return Err((
            "uses a mask with linearRGB colours, which is not supported yet".into(),
            "Remove color-interpolation from the mask".into(),
        ));
    }
    dashes(tree.root())?;
    Ok(tree)
}

fn dashes(g: &usvg::Group) -> Result<(), Problem> {
    for node in g.children() {
        if let usvg::Node::Group(g) = node {
            dashes(g)?;
        }
        if let usvg::Node::Path(p) = node
            && let Some(dash) = p.stroke().and_then(|s| s.dasharray())
        {
            let dash: Vec<f64> = dash.iter().map(|d| f64::from(*d)).collect();
            crate::limits::dashes(&outline(p), &dash)?;
        }
        let mut found = Ok(());
        node.subroots(|g| {
            if found.is_ok() {
                found = dashes(g);
            }
        });
        found?;
    }
    Ok(())
}

fn affine(t: usvg::Transform) -> Affine {
    Affine::new([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from))
}

fn outline(path: &usvg::Path) -> BezPath {
    let p = |p: usvg::tiny_skia_path::Point| (f64::from(p.x), f64::from(p.y));
    let mut out = BezPath::new();
    for s in path.data().segments() {
        match s {
            PathSegment::MoveTo(a) => out.move_to(p(a)),
            PathSegment::LineTo(a) => out.line_to(p(a)),
            PathSegment::QuadTo(a, b) => out.quad_to(p(a), p(b)),
            PathSegment::CubicTo(a, b, c) => out.curve_to(p(a), p(b), p(c)),
            PathSegment::Close => out.close_path(),
        }
    }
    out
}

fn rule(r: usvg::FillRule) -> Fill {
    if r == usvg::FillRule::EvenOdd {
        Fill::EvenOdd
    } else {
        Fill::NonZero
    }
}

/// The outline and fill rule of a clip path that is a single shape.
fn single(clip: &usvg::ClipPath) -> Option<(BezPath, Fill)> {
    let mut t = affine(clip.transform());
    let mut nodes = clip.root().children();
    loop {
        match nodes {
            [usvg::Node::Path(p)] if p.is_visible() => {
                return Some((t * outline(p), rule(p.fill()?.rule())));
            }
            [usvg::Node::Group(g)] if g.clip_path().is_none() && g.mask().is_none() => {
                t *= affine(g.transform());
                nodes = g.children();
            }
            _ => return None,
        }
    }
}

/// Draws something on a canvas of its own that is `w` x `h` pixels.
fn apart(w: u16, h: u16, draw: impl FnOnce(&mut RenderContext)) -> Pixmap {
    let mut c = RenderContext::new(w, h);
    draw(&mut c);
    c.flush();
    let mut pixels = Pixmap::new(w, h);
    c.render(&mut pixels, &mut Resources::new());
    pixels
}

fn group(c: &mut RenderContext, g: &usvg::Group, t: Affine) {
    let t = t * affine(g.transform());
    let mut layers = 0;
    let (w, h) = (c.width(), c.height());
    let mut clip = g.clip_path();
    while let Some(p) = clip {
        if let Some((path, fill)) = single(p) {
            c.set_transform(t);
            c.set_fill_rule(fill);
            c.push_clip_layer(&crate::smooth(&path, t));
            c.set_fill_rule(Fill::NonZero);
        } else {
            // Several shapes clip to all of their areas together.
            let shapes = apart(w, h, |c| group(c, p.root(), t * affine(p.transform())));
            c.push_mask_layer(Mask::new_alpha(&shapes));
        }
        layers += 1;
        clip = p.clip_path();
    }
    let mut mask = g.mask();
    while let Some(m) = mask {
        let r = m.rect();
        let shapes = apart(w, h, |c| {
            c.set_transform(t);
            c.push_clip_layer(
                &Rect::new(
                    r.left().into(),
                    r.top().into(),
                    r.right().into(),
                    r.bottom().into(),
                )
                .to_path(0.1),
            );
            group(c, m.root(), t);
            c.pop_layer();
        });
        let alpha = m.kind() == usvg::MaskType::Alpha;
        c.push_mask_layer(if alpha {
            Mask::new_alpha(&shapes)
        } else {
            Mask::new_luminance(&shapes)
        });
        layers += 1;
        mask = m.mask();
    }
    if g.should_isolate() {
        c.push_layer(
            None,
            Some(BlendMode::new(
                mix(g.blend_mode()),
                if g.blend_mode() == usvg::BlendMode::PlusLighter {
                    Compose::PlusLighter
                } else {
                    Compose::SrcOver
                },
            )),
            Some(g.opacity().get()),
            None,
            None,
        );
        layers += 1;
    }
    for node in g.children() {
        match node {
            usvg::Node::Group(g) => group(c, g, t),
            usvg::Node::Path(p) if p.is_visible() => {
                let path = outline(p);
                c.set_transform(t);
                let order = if p.paint_order() == usvg::PaintOrder::FillAndStroke {
                    [true, false]
                } else {
                    [false, true]
                };
                for fill in order {
                    if fill && let Some(f) = p.fill() {
                        paint(c, f.paint(), f.opacity().get(), t);
                        c.set_fill_rule(rule(f.rule()));
                        c.fill_path(&crate::smooth(&path, t));
                        c.set_fill_rule(Fill::NonZero);
                    } else if !fill && let Some(s) = p.stroke() {
                        paint(c, s.paint(), s.opacity().get(), t);
                        c.fill_path(&crate::line(&path, &stroke(s), t));
                    }
                    c.reset_paint_transform();
                }
            }
            _ => {}
        }
    }
    for _ in 0..layers {
        c.pop_layer();
    }
}

fn mix(b: usvg::BlendMode) -> Mix {
    use usvg::BlendMode as B;
    match b {
        B::Normal | B::PlusLighter => Mix::Normal,
        B::Multiply => Mix::Multiply,
        B::Screen => Mix::Screen,
        B::Overlay => Mix::Overlay,
        B::Darken => Mix::Darken,
        B::Lighten => Mix::Lighten,
        B::ColorDodge => Mix::ColorDodge,
        B::ColorBurn => Mix::ColorBurn,
        B::HardLight => Mix::HardLight,
        B::SoftLight => Mix::SoftLight,
        B::Difference => Mix::Difference,
        B::Exclusion => Mix::Exclusion,
        B::Hue => Mix::Hue,
        B::Saturation => Mix::Saturation,
        B::Color => Mix::Color,
        B::Luminosity => Mix::Luminosity,
    }
}

fn stroke(s: &usvg::Stroke) -> Stroke {
    let join = match s.linejoin() {
        usvg::LineJoin::Round => Join::Round,
        usvg::LineJoin::Bevel => Join::Bevel,
        _ => Join::Miter,
    };
    let cap = match s.linecap() {
        usvg::LineCap::Butt => Cap::Butt,
        usvg::LineCap::Round => Cap::Round,
        usvg::LineCap::Square => Cap::Square,
    };
    let line = Stroke::new(s.width().get().into())
        .with_join(join)
        .with_caps(cap)
        .with_miter_limit(s.miterlimit().get().into());
    match s.dasharray() {
        Some(d) => line.with_dashes(s.dashoffset().into(), d.iter().map(|d| f64::from(*d))),
        None => line,
    }
}

/// Sets the paint for a shape that `t` places on the canvas.
fn paint(c: &mut RenderContext, p: &usvg::Paint, opacity: f32, t: Affine) {
    let stops = |g: &usvg::BaseGradient| -> Vec<ColorStop> {
        g.stops()
            .iter()
            .map(|s| ColorStop {
                offset: s.offset().get(),
                color: color(s.color(), s.opacity().get() * opacity).into(),
            })
            .collect()
    };
    let extend = |g: &usvg::BaseGradient| match g.spread_method() {
        usvg::SpreadMethod::Pad => Extend::Pad,
        usvg::SpreadMethod::Reflect => Extend::Reflect,
        usvg::SpreadMethod::Repeat => Extend::Repeat,
    };
    match p {
        usvg::Paint::Color(rgb) => c.set_paint(Brush::Solid(color(*rgb, opacity))),
        usvg::Paint::LinearGradient(g) => {
            c.set_paint_transform(affine(g.transform()));
            let line = Gradient::new_linear(
                (f64::from(g.x1()), f64::from(g.y1())),
                (f64::from(g.x2()), f64::from(g.y2())),
            );
            c.set_paint(line.with_extend(extend(g)).with_stops(stops(g).as_slice()));
        }
        usvg::Paint::RadialGradient(g) => {
            c.set_paint_transform(affine(g.transform()));
            let circles = Gradient::new_two_point_radial(
                (f64::from(g.fx()), f64::from(g.fy())),
                g.fr().get(),
                (f64::from(g.cx()), f64::from(g.cy())),
                g.r().get(),
            );
            c.set_paint(
                circles
                    .with_extend(extend(g))
                    .with_stops(stops(g).as_slice()),
            );
        }
        usvg::Paint::Pattern(p) => {
            // One tile is drawn as large as it will be seen, and then repeated.
            // Its contents are measured from its own corner.
            let place = affine(p.transform());
            let [a, b, x, y, ..] = (t * place).as_coeffs();
            let r = p.rect();
            let (w, h) = (f64::from(r.width()), f64::from(r.height()));
            let pixels = |side: f64, scale: f64| (side * scale).round().clamp(1.0, 4096.0);
            let (tile_w, tile_h) = (pixels(w, a.hypot(b)), pixels(h, x.hypot(y)));
            let corner = Affine::translate((f64::from(r.x()), f64::from(r.y())));
            let size = Affine::scale_non_uniform(w / tile_w, h / tile_h);
            let tile = apart(tile_w as u16, tile_h as u16, |c| {
                group(c, p.root(), size.inverse())
            });
            c.set_paint_transform(place * corner * size);
            let sampler = ImageSampler::new()
                .with_extend(Extend::Repeat)
                .with_quality(ImageQuality::Medium)
                .with_alpha(opacity);
            c.set_paint(PaintType::Image(ImageBrush {
                image: ImageSource::Pixmap(Arc::new(tile)),
                sampler,
            }));
        }
    }
}

fn color(c: usvg::Color, opacity: f32) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.red, c.green, c.blue, 255).multiply_alpha(opacity)
}

/// A PNG or JPEG file as red, green, blue and opacity, not premultiplied.
pub fn pixels(data: &[u8], room: &mut u64) -> Result<([u32; 2], Vec<u8>), Problem> {
    if data.starts_with(&[0xFF, 0xD8]) {
        let photo = jpeg(data, room)?;
        let size = [photo.width().into(), photo.height().into()];
        return Ok((size, photo.data_as_u8_slice().to_vec()));
    }
    if !data.starts_with(b"\x89PNG") {
        return Err((
            "is not a PNG or JPEG file".into(),
            "Save the picture as PNG or JPEG".into(),
        ));
    }
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let info = decoder.read_header_info().map_err(unusable)?;
    let size = [info.width, info.height];
    reserve(size[0], size[1], room)?;
    let mut reader = decoder.read_info().map_err(unusable)?;
    let bytes = reader
        .output_buffer_size()
        .ok_or_else(|| unusable("it is too large"))?;
    let mut raw = vec![0; bytes];
    let info = reader.next_frame(&mut raw).map_err(unusable)?;
    raw.truncate(info.buffer_size());
    let out: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => raw,
        png::ColorType::Rgb => {
            let rgb = raw.as_chunks::<3>().0;
            rgb.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect()
        }
        png::ColorType::GrayscaleAlpha => {
            let grey = raw.as_chunks::<2>().0;
            grey.iter().flat_map(|[v, a]| [*v, *v, *v, *a]).collect()
        }
        _ => raw.iter().flat_map(|v| [*v, *v, *v, 255]).collect(),
    };
    if out.len() as u64 != u64::from(size[0]) * u64::from(size[1]) * 4 {
        return Err(unusable("it is incomplete"));
    }
    Ok((size, out))
}
