//! Lays out text with fonts from the scene's own files, never from the system.
use std::collections::HashMap;
use std::sync::Arc;

use chitrak_scene::{Prop, Value};
use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride, SourceCache};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, GlyphRun, Layout,
    LayoutContext, LineHeight, OverflowWrap, PositionedLayoutItem, StyleProperty,
};

use skrifa::raw::{FileRef, TableProvider};
use skrifa::string::StringId;
use skrifa::{MetadataProvider, Tag};

use crate::eval::Look;

/// Every font file has a collection of its own under this name, so a text can
/// never take a letter from another font.
const FAMILY: &str = "font";

#[derive(Clone)]
pub struct Font(FontContext);

impl Font {
    pub fn new(data: Vec<u8>) -> Option<Font> {
        if !complete(&data) {
            return None;
        }
        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        let name = FontInfoOverride {
            family_name: Some(FAMILY),
            ..Default::default()
        };
        let found = collection.register_fonts(Blob::new(Arc::new(data)), Some(name));
        found.iter().any(|(_, fonts)| !fonts.is_empty()).then(|| {
            Font(FontContext {
                collection,
                source_cache: SourceCache::default(),
            })
        })
    }
}

/// What is in a font file.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FontFacts {
    pub family: String,
    /// The lightest and the boldest weight.
    pub weights: [f32; 2],
    /// How many different characters it has.
    pub characters: usize,
}

/// `None` when the file is not a usable font.
pub fn font_facts(data: &[u8]) -> Option<FontFacts> {
    if !complete(data) {
        return None;
    }
    let font = FileRef::new(data).ok()?.fonts().next()?.ok()?;
    let name = |id| {
        let mut found = font.localized_strings(id);
        found.next().map(|s| s.chars().collect::<String>())
    };
    let family = name(StringId::TYPOGRAPHIC_FAMILY_NAME).or_else(|| name(StringId::FAMILY_NAME));
    let axes = font.axes();
    let weight = axes.iter().find(|a| a.tag() == Tag::new(b"wght"));
    let own = font.attributes().weight.value();
    Some(FontFacts {
        family: family.unwrap_or_default(),
        weights: weight.map_or([own; 2], |a| [a.min_value(), a.max_value()]),
        characters: font.charmap().mappings().count(),
    })
}

/// Whether every font in the file has what drawing needs. The libraries stop the
/// program without some of these tables, and draw nothing without the others.
fn complete(data: &[u8]) -> bool {
    let Ok(file) = FileRef::new(data) else {
        return false;
    };
    file.fonts().all(|font| {
        font.is_ok_and(|f| {
            let letters = f.outline_glyphs().format().is_some() || !f.bitmap_strikes().is_empty();
            f.head().is_ok_and(|h| h.units_per_em() > 0)
                && f.maxp().is_ok()
                && f.hhea().is_ok()
                && f.hmtx().is_ok()
                && letters
        })
    })
}

pub struct Laid {
    pub layout: Layout<()>,
    pub size: [f64; 2],
}

/// Fonts and finished layouts of one thread.
#[derive(Default)]
pub struct Texts {
    fonts: HashMap<String, Font>,
    context: LayoutContext<()>,
    laid: HashMap<(usize, [u64; 5]), Arc<Laid>>,
}

impl Texts {
    pub fn new(fonts: &HashMap<String, Font>) -> Texts {
        Texts {
            fonts: fonts.clone(),
            context: LayoutContext::new(),
            laid: HashMap::new(),
        }
    }

    pub fn lay(&mut self, look: &Look) -> Option<Arc<Laid>> {
        let o = look.object;
        let Some(Value::File(file)) = o.set.get(&Prop::Font) else {
            return None;
        };
        let wrap = look.get(Prop::Wrap).map(|w| w[0]);
        let [size, weight, line, spacing] = [
            (Prop::Size, 16.0),
            (Prop::Weight, 400.0),
            (Prop::Line, 1.2),
            (Prop::Spacing, 0.0),
        ]
        .map(|(p, d)| look.number(p, d));
        // The scene does not move while its artist lives, so an address names one object.
        let key = (
            std::ptr::from_ref(o) as usize,
            [size, weight, line, spacing, wrap.unwrap_or(-1.0)].map(f64::to_bits),
        );
        if let Some(laid) = self.laid.get(&key) {
            return Some(laid.clone());
        }
        let font = self.fonts.get_mut(file)?;
        let mut b = self
            .context
            .ranged_builder(&mut font.0, &o.content, 1.0, false);
        b.push_default(StyleProperty::FontFamily(FontFamily::named(FAMILY)));
        b.push_default(StyleProperty::FontSize(size as f32));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(weight as f32)));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            line as f32,
        )));
        b.push_default(StyleProperty::LetterSpacing(spacing as f32));
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        let mut layout = b.build(&o.content);
        let align = match look.word(Prop::Align) {
            Some("left") => Alignment::Left,
            Some("center") => Alignment::Center,
            Some("right") => Alignment::Right,
            _ => Alignment::Start,
        };
        // This library aligns the lines while it breaks them.
        layout.set_alignment(align, AlignmentOptions::default());
        layout.break_all_lines(wrap.map(|w| w as f32));
        let laid = Arc::new(Laid {
            size: [
                wrap.unwrap_or(f64::from(layout.width())),
                f64::from(layout.height()),
            ],
            layout,
        });
        // Text whose size is animated has a new layout in every frame.
        if self.laid.len() > 4096 {
            self.laid.clear();
        }
        self.laid.insert(key, laid.clone());
        Some(laid)
    }
}

impl Laid {
    pub fn glyph_runs(&self) -> Vec<GlyphRun<'_, ()>> {
        let items = self
            .layout
            .lines()
            .flat_map(|l| l.items().collect::<Vec<_>>());
        let runs = items.filter_map(|i| match i {
            PositionedLayoutItem::GlyphRun(run) => Some(run),
            _ => None,
        });
        runs.collect()
    }

    /// Letters the font does not have.
    pub fn missing(&self, text: &str) -> String {
        let mut missing = String::new();
        for cluster in self
            .layout
            .lines()
            .flat_map(|l| l.runs().collect::<Vec<_>>())
            .flat_map(|r| r.clusters().collect::<Vec<_>>())
        {
            let letters = &text[cluster.text_range()];
            if cluster.glyphs().any(|g| g.id == 0)
                && !letters.chars().all(|c| c.is_whitespace() || c.is_control())
                && !missing.contains(letters)
            {
                missing.push_str(letters);
            }
        }
        missing
    }

    /// True if the font has no such weight and would need to be thickened.
    pub fn false_bold(&self) -> bool {
        self.layout
            .lines()
            .flat_map(|l| l.runs().collect::<Vec<_>>())
            .any(|r| r.synthesis().embolden())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chitrak_scene::Moment;
    use chitrak_scene::Scene;

    const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");

    /// Glyph numbers and places from `suites/text/reference.json`, made by HarfBuzz.
    #[test]
    fn letters_are_where_harfbuzz_puts_them() {
        let file = std::fs::read_to_string(format!("{SUITES}/text/reference.json")).unwrap();
        let file: serde_json::Value = serde_json::from_str(&file).unwrap();
        let samples = file["samples"].as_array().unwrap();
        let (mut worst, mut wrong) = (0.0f64, vec![]);
        for s in samples {
            let (text, name) = (s["text"].as_str().unwrap(), s["font"].as_str().unwrap());
            if !name.contains('/') && !cfg!(windows) {
                println!("{} not tested: {name} comes with Windows", s["script"]);
                continue;
            }
            let path = if name.contains('/') {
                format!("{SUITES}/assets/{name}")
            } else {
                format!("C:/Windows/Fonts/{name}")
            };
            let fonts = HashMap::from([(
                "f.ttf".to_string(),
                Font::new(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap(),
            )]);
            let scene = format!(
                "size 100x100 fps 30 length 1s\ntext \"{text}\" font \"f.ttf\" size 100 fill #FFFFFF weight {}",
                s["weight"]
            );
            let scene = Scene::parse(&scene, &[]).unwrap();
            let look = Look {
                object: &scene.objects[0],
                time: Moment::of_frame(0, [30, 1]),
                frame: [100.0; 2],
            };
            let laid = Texts::new(&fonts).lay(&look).unwrap();
            let baseline = laid.layout.first_baseline().unwrap();
            let ours: Vec<(u32, f64, f64)> = laid
                .layout
                .lines()
                .flat_map(|l| l.items().collect::<Vec<_>>())
                .filter_map(|i| match i {
                    parley::PositionedLayoutItem::GlyphRun(r) => {
                        Some(r.positioned_glyphs().collect::<Vec<_>>())
                    }
                    _ => None,
                })
                .flatten()
                .map(|g| (g.id, f64::from(g.x), f64::from(baseline - g.y)))
                .collect();
            let scale = 100.0 / s["em"].as_f64().unwrap();
            let theirs: Vec<(u32, f64, f64)> = s["glyphs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| {
                    (
                        g[0].as_u64().unwrap() as u32,
                        g[1].as_f64().unwrap() * scale,
                        g[2].as_f64().unwrap() * scale,
                    )
                })
                .collect();
            let off = if ours.iter().map(|g| g.0).eq(theirs.iter().map(|g| g.0)) {
                ours.iter()
                    .zip(&theirs)
                    .map(|(a, b)| (a.1 - b.1).abs().max((a.2 - b.2).abs()))
                    .fold(0.0, f64::max)
            } else {
                f64::INFINITY
            };
            if off.is_finite() {
                worst = worst.max(off);
            }
            // A twentieth of a pixel at a letter size of 100 px.
            if off > 0.05 {
                wrong.push(format!(
                    "{} {text}: off by {off}\n  ours   {ours:.1?}\n  theirs {theirs:.1?}",
                    s["script"]
                ));
            }
        }
        println!(
            "{} samples, largest distance {worst:.4} px at size 100",
            samples.len()
        );
        assert!(
            samples.len() >= 30 && wrong.is_empty(),
            "{} wrong\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }
}
