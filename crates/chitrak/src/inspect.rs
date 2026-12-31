//! Lists what is in a scene, a model or a drawing.
use std::path::Path;

use chitrak_draw::FontFacts;
use chitrak_scene::{Field, Object, fields};
use chitrak_world::ModelFacts;

use crate::check::{self, Failure};

#[derive(serde::Serialize)]
pub struct Facts {
    pub ok: bool,
    pub size: [u32; 2],
    /// Frames per second as a fraction.
    pub fps: [u32; 2],
    pub seconds: f64,
    pub frames: u32,
    pub objects: usize,
    /// The `let` lines.
    pub values: Vec<Field>,
    pub models: Vec<ModelFacts>,
    pub pictures: Vec<Picture>,
    pub fonts: Vec<Font>,
    pub notes: Vec<String>,
}

#[derive(serde::Serialize)]
pub struct Picture {
    pub name: String,
    pub size: [f64; 2],
}

#[derive(serde::Serialize)]
pub struct Font {
    pub name: String,
    #[serde(flatten)]
    pub facts: FontFacts,
}

pub fn run(file: &Path, allow: &[std::path::PathBuf]) -> Result<Facts, Failure> {
    let open = check::open(file, &[], allow, None)?;
    let scene = open.artist.scene();
    let own = open.used[0].clone();
    let home = own.parent().unwrap_or(&own);
    let mut used = open.used[1..].to_vec();
    used.sort();
    used.dedup();
    let (mut pictures, mut fonts) = (vec![], vec![]);
    for path in used {
        let short = path.strip_prefix(home).unwrap_or(&path);
        let name = short.to_string_lossy().replace('\\', "/");
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        if let Some(facts) = chitrak_draw::font_facts(&data) {
            fonts.push(Font { name, facts });
        } else if let Some(size) = chitrak_draw::picture_size(&data) {
            pictures.push(Picture { name, size });
        }
    }
    let values = match file.extension() {
        Some(e) if e.eq_ignore_ascii_case("scene") => {
            fields(&std::fs::read_to_string(file).unwrap_or_default())
        }
        _ => vec![],
    };
    fn count(objects: &[Object]) -> usize {
        objects.iter().map(|o| 1 + count(&o.objects)).sum()
    }
    Ok(Facts {
        ok: true,
        size: scene.size,
        fps: scene.fps,
        seconds: scene.length.0 as f64 / 1e6,
        frames: open.artist.frames(),
        objects: count(&scene.objects),
        values,
        models: open.stage.as_ref().map_or(vec![], |s| s.models()),
        pictures,
        fonts,
        notes: open.stage.map_or(vec![], |s| s.notes().to_vec()),
    })
}

impl std::fmt::Display for Facts {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [w, h] = self.size;
        let fps = f64::from(self.fps[0]) / f64::from(self.fps[1]);
        let fps = (fps * 100.0).round() / 100.0;
        writeln!(
            f,
            "{w}x{h}, {fps} frames a second, {} s, {} frames, {} objects",
            self.seconds, self.frames, self.objects
        )?;
        for v in &self.values {
            write!(f, "value    {} = {}", v.name, v.value)?;
            if !v.help.is_empty() {
                write!(f, "  ({})", v.help)?;
            }
            writeln!(f)?;
        }
        for m in &self.models {
            let [x, y, z] = m.metres;
            writeln!(
                f,
                "model    {}: {} triangles, {x:.3} x {y:.3} x {z:.3} m",
                m.name, m.triangles
            )?;
            if !m.materials.is_empty() {
                writeln!(f, "         materials: {}", m.materials.join(", "))?;
            }
            for c in &m.clips {
                writeln!(f, "         clip \"{}\": {:.2} s", c.name, c.seconds)?;
            }
            for [w, h] in &m.pictures {
                writeln!(f, "         picture inside: {w}x{h}")?;
            }
        }
        for p in &self.pictures {
            writeln!(f, "picture  {}: {}x{}", p.name, p.size[0], p.size[1])?;
        }
        for font in &self.fonts {
            let FontFacts {
                family,
                weights: [a, b],
                characters,
            } = &font.facts;
            let weights = if a == b {
                format!("weight {a}")
            } else {
                format!("weights {a} to {b}")
            };
            writeln!(
                f,
                "font     {}: {family}, {weights}, {characters} characters",
                font.name
            )?;
        }
        for n in &self.notes {
            writeln!(f, "note: {n}")?;
        }
        Ok(())
    }
}
