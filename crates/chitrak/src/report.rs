//! Looks at a scene as a careful viewer would: which words cannot be read or
//! leave the picture, and what is never in view. Also makes a small preview.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use chitrak_draw::{Canvas, Seen};
use chitrak_scene::{Error, Kind};
use chitrak_world::{Choice, Gpu, Quality};

use crate::check::{Failure, Open};
use crate::render::{Film, film};

/// Moments at which the places of all objects are compared.
const MOMENTS: u32 = 24;
/// Frames that are drawn to measure contrast.
const CLOSE: usize = 8;
/// The report is made at this size or smaller.
const LONG: f64 = 1920.0;
/// White space between the pictures of the preview, in pixels.
const GAP: u32 = 4;
/// More problems than this are only counted.
const TOLD: usize = 20;
/// For normal text, from WCAG 2.
const READABLE: f64 = 4.5;

#[derive(serde::Serialize)]
pub struct Report {
    /// The frames in the preview, left to right and top to bottom.
    pub shown_seconds: Vec<f64>,
    pub problems: Vec<Error>,
    /// Texts whose contrast is unknown, because there are too many different moments.
    #[serde(skip_serializing_if = "is_zero")]
    pub texts_not_measured: usize,
    /// How much of the shown frames is pure black and pure white, in percent.
    pub black_percent: f64,
    pub white_percent: f64,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The report, and the preview as red, green, blue and opacity.
pub struct Look {
    pub report: Report,
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// What is known about one text over all moments.
#[derive(Default)]
struct Text {
    line: usize,
    name: String,
    /// Moments when it stands still, with its opacity and whether it is partly outside.
    still: Vec<(usize, f32, bool)>,
}

/// `frame` looks at one frame only.
pub fn look(
    open: Open,
    frame: Option<u32>,
    device: &Choice,
    gpu: &OnceLock<Gpu>,
) -> Result<Look, Failure> {
    let scene = open.artist.scene();
    let [w, h] = scene.size.map(f64::from);
    let fps = scene.fps.map(f64::from);
    let second = |n: u32| f64::from(n) * fps[1] / fps[0];
    let count = open.artist.frames();
    let spread = |n: u32| -> Vec<u32> {
        let at = |i| ((2 * i + 1) as u64 * u64::from(count) / (2 * n) as u64) as u32;
        let mut all: Vec<u32> = (0..n).map(at).collect();
        all.dedup();
        all
    };
    let moments = frame.map_or_else(|| spread(MOMENTS), |n| vec![n]);
    let mut shown = match moments.len() {
        n if n > 4 => [1, 3, 5, 7].map(|i| moments[i * n / 8]).to_vec(),
        _ => moments.clone(),
    };
    shown.dedup();
    let small = (LONG / w.max(h)).min(1.0);
    let size = [w, h].map(|s| (s * small).round().max(1.0) as u32);
    let mut problems = Problems::default();

    let mut canvas = open.artist.canvas_at(size);
    let mut texts: HashMap<usize, Text> = HashMap::new();
    let mut unseen: BTreeMap<(usize, usize), (String, bool)> = BTreeMap::new();
    let mut crossed = BTreeSet::new();
    let picture = [0.0, 0.0, f64::from(size[0]), f64::from(size[1])];
    for (m, n) in moments.iter().enumerate() {
        let now = open.artist.seen(*n, &mut canvas, false);
        // One frame alone counts as it is.
        let other = match (frame, *n + 1 < count) {
            (Some(_), _) => None,
            (_, true) => Some(n + 1),
            _ => n.checked_sub(1),
        };
        let next = other.map(|n| open.artist.seen(n, &mut canvas, false));
        let places: HashMap<usize, &Seen> = next.iter().flatten().map(|s| (s.id, s)).collect();
        let still = |s: &Seen| {
            next.is_none()
                || places
                    .get(&s.id)
                    .is_some_and(|o| o.boxes == s.boxes && o.opacity == s.opacity)
        };
        let mut standing: Vec<&Seen> = vec![];
        for s in &now {
            let inside = s.boxes.iter().any(|b| shared(*b, picture) > 0.0);
            let empty = s.boxes.iter().all(|b| area(*b) <= 0.0);
            let known = unseen.entry((s.line, s.id));
            known.or_insert_with(|| (name(s.kind, &s.content), false)).1 |= inside || empty;
            if s.kind != Kind::Text || !inside {
                continue;
            }
            let t = texts.entry(s.id).or_insert_with(|| Text {
                line: s.line,
                name: name(s.kind, &s.content),
                still: vec![],
            });
            if still(s) {
                let past = |b: &[f64; 4]| {
                    b[0] < -1.0 || b[1] < -1.0 || b[2] > picture[2] + 1.0 || b[3] > picture[3] + 1.0
                };
                t.still.push((m, s.opacity, s.boxes.iter().any(past)));
                if s.opacity > 0.1 {
                    standing.push(s);
                }
            }
        }
        for (i, b) in standing.iter().enumerate() {
            for a in &standing[..i] {
                // The same words twice are one text with a second colour or outline.
                if a.content != b.content && overlap(a, b) && crossed.insert((a.id, b.id)) {
                    problems.add(
                        b.line,
                        format!(
                            "{} overlaps {} (line {}) at {:.1} s",
                            name(b.kind, &b.content),
                            name(a.kind, &a.content),
                            a.line,
                            second(*n)
                        ),
                        "Move one of them, make it smaller, or show them one after the other",
                    );
                }
            }
        }
        if let Some(stage) = open.stage.as_ref().filter(|_| open.artist.shows_world(*n)) {
            for s in stage.in_view(*n) {
                let known = unseen.entry((s.line, s.id));
                known.or_insert_with(|| (name(s.kind, &s.content), false)).1 |= s.seen;
            }
        }
    }
    for ((line, _), (name, seen)) in &unseen {
        if !seen {
            problems.add(
                *line,
                format!("{name} is never in the picture"),
                "Move it, or in 3D point the camera at it with look",
            );
        }
    }
    for t in texts.values() {
        if let Some((m, ..)) = t.still.iter().find(|(_, _, past)| *past) {
            problems.add(
                t.line,
                format!(
                    "{} is partly outside the picture at {:.1} s",
                    t.name,
                    second(moments[*m])
                ),
                "Make it smaller, move it, or give it a wrap width",
            );
        }
    }

    // Moments at which a text stands still and is as clear as it gets.
    let clear: HashMap<usize, BTreeSet<u32>> = texts
        .iter()
        .filter_map(|(id, t)| {
            let most = t.still.iter().map(|s| s.1).reduce(f32::max)?;
            let clear = t.still.iter().filter(|s| s.1 >= most - 0.01);
            Some((*id, clear.map(|s| moments[s.0]).collect()))
        })
        .collect();
    // Besides the frames of the preview, as few as possible to see every text.
    let mut frames: BTreeSet<u32> = shown.iter().copied().collect();
    let mut left: Vec<&BTreeSet<u32>> = clear.values().collect();
    left.retain(|t| t.is_disjoint(&frames));
    while !left.is_empty() && frames.len() < shown.len() + CLOSE {
        let covers = |n: u32| left.iter().filter(|t| t.contains(&n)).count();
        let Some(best) = moments.iter().copied().max_by_key(|n| covers(*n)) else {
            break;
        };
        frames.insert(best);
        left.retain(|t| !t.contains(&best));
    }
    let texts_not_measured = left.len();
    let frames: Vec<u32> = frames.into_iter().collect();
    let close: BTreeMap<u32, Vec<usize>> = frames
        .iter()
        .map(|n| {
            let here = clear.iter().filter(|(_, at)| at.contains(n));
            (*n, here.map(|(id, _)| *id).collect())
        })
        .collect();

    let film = film(
        open,
        size,
        &frames,
        Quality::Draft,
        device,
        gpu,
        &mut vec![],
    )?;
    let drawn = draw(&film, &frames, &close)?;

    let (tiles, tile) = tiles(size, shown.len());
    let mut sheet = Sheet::new(tiles, tile);
    let (mut black, mut white, mut all) = (0u64, 0u64, 0u64);
    let mut best: HashMap<usize, (f64, u32)> = HashMap::new();
    for (n, one) in frames.iter().zip(&drawn) {
        for (id, contrast) in &one.contrasts {
            // A mask may still hide a text, or a picture behind it may change.
            let known = best.entry(*id).or_insert((*contrast, *n));
            if *contrast > known.0 {
                *known = (*contrast, *n);
            }
        }
        if let Some(i) = shown.iter().position(|s| s == n) {
            for p in one.pixels.as_chunks::<4>().0 {
                all += 1;
                black += u64::from(*p == [0, 0, 0, 255]);
                white += u64::from(*p == [255; 4]);
            }
            sheet.put(i, &one.pixels, size);
        }
    }
    for (id, (contrast, n)) in best {
        let t = &texts[&id];
        let (name, at) = (&t.name, second(n));
        if contrast < 1.2 {
            problems.add(
                t.line,
                format!("{name} can hardly be seen at {at:.1} s: a contrast of {contrast:.1} to 1"),
                "Something covers it, or it has the colour of what is behind it",
            );
        } else if contrast < READABLE {
            let contrast = (contrast * 10.0).floor() / 10.0;
            problems.add(
                t.line,
                format!("{name} has a contrast of only {contrast:.1} to 1 at {at:.1} s"),
                "Use a lighter or darker colour, or put a box behind it, for 4.5 to 1",
            );
        }
    }
    let percent = |n: u64| (n as f64 * 1000.0 / all.max(1) as f64).round() / 10.0;
    Ok(Look {
        report: Report {
            shown_seconds: shown
                .iter()
                .map(|n| (second(*n) * 100.0).round() / 100.0)
                .collect(),
            problems: problems.end(),
            texts_not_measured,
            black_percent: percent(black),
            white_percent: percent(white),
        },
        size: sheet.size,
        pixels: sheet.pixels,
    })
}

#[derive(Default)]
struct Problems(Vec<Error>);

impl Problems {
    fn add(&mut self, line: usize, message: String, fix: &str) {
        self.0.push(Error::new(line, message, fix));
    }

    fn end(mut self) -> Vec<Error> {
        self.0
            .sort_by(|a, b| (a.line, &a.message).cmp(&(b.line, &b.message)));
        if self.0.len() > TOLD {
            let more = self.0.len() - TOLD;
            self.0.truncate(TOLD);
            let fix = "Correct these first, then render again";
            self.0.push(Error::new(0, format!("and {more} more"), fix));
        }
        self.0
    }
}

/// How an object is called in a sentence.
fn name(kind: Kind, content: &str) -> String {
    let line = content.lines().next().unwrap_or("");
    let short: String = line.chars().take(30).collect();
    let more = if short.len() < content.trim_end().len() {
        "..."
    } else {
        ""
    };
    match kind {
        Kind::Text | Kind::Text3 => format!("\"{short}{more}\""),
        Kind::Image | Kind::Image3 | Kind::Model => {
            format!("the {} {content}", kind.name())
        }
        _ => format!("this {}", kind.name()),
    }
}

fn area([x0, y0, x1, y1]: [f64; 4]) -> f64 {
    (x1 - x0).max(0.0) * (y1 - y0).max(0.0)
}

fn shared(a: [f64; 4], b: [f64; 4]) -> f64 {
    area([
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ])
}

/// Whether the letters of two texts lie on each other. A twentieth may touch.
fn overlap(a: &Seen, b: &Seen) -> bool {
    a.boxes.iter().any(|a| {
        let most = |b: &[f64; 4]| area(*a).min(area(*b)) * 0.05;
        b.boxes.iter().any(|b| shared(*a, *b) > most(b))
    })
}

struct Drawn {
    pixels: Vec<u8>,
    /// For each text that is measured in this frame.
    contrasts: Vec<(usize, f64)>,
}

fn draw(
    film: &Film,
    frames: &[u32],
    close: &BTreeMap<u32, Vec<usize>>,
) -> Result<Vec<Drawn>, Failure> {
    let one = |n: u32, canvas: &mut Canvas| -> Result<Drawn, Failure> {
        crate::render::guarded(|| {
            let world = film.world(n)?;
            let pixels = film.artist.draw(n, canvas, world.as_deref());
            let mut contrasts = vec![];
            if let Some(ids) = close.get(&n) {
                let behind = film.artist.draw_wordless(n, canvas, world.as_deref());
                let seen = film.artist.seen(n, canvas, true);
                for s in seen.iter().filter(|s| ids.contains(&s.id)) {
                    let found = contrast(&s.points, &pixels, &behind, film.size);
                    contrasts.extend(found.map(|c| (s.id, c)));
                }
            }
            Ok(Drawn { pixels, contrasts })
        })
    };
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![]);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores.min(frames.len()) {
            s.spawn(|| {
                let mut canvas = film.artist.canvas_at(film.size);
                while let i = next.fetch_add(1, Ordering::Relaxed)
                    && let Some(n) = frames.get(i)
                {
                    let drawn = one(*n, &mut canvas);
                    let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                    done.push((i, drawn));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, d)| d).collect()
}

/// The contrast between letters and what is behind them. A fifth of the places
/// may be worse. `None` when nothing is known to be behind them.
fn contrast(points: &[[f64; 2]], front: &[u8], behind: &[u8], size: [u32; 2]) -> Option<f64> {
    let light = |p: &[u8]| {
        let one = |v: u8| {
            let c = f64::from(v) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * one(p[0]) + 0.7152 * one(p[1]) + 0.0722 * one(p[2])
    };
    let mut all: Vec<f64> = points
        .iter()
        .filter(|[x, y]| {
            (0.0..f64::from(size[0])).contains(x) && (0.0..f64::from(size[1])).contains(y)
        })
        .filter_map(|[x, y]| {
            let i = (*y as usize * size[0] as usize + *x as usize) * 4;
            let (a, b) = (&front[i..i + 4], &behind[i..i + 4]);
            let (a, b) = (b[3] == 255).then(|| (light(a), light(b)))?;
            Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
        })
        .collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 5).copied()
}

/// How many pictures lie across and down, and the size of each.
fn tiles([w, h]: [u32; 2], count: usize) -> ([u32; 2], [u32; 2]) {
    let tiles = match count {
        1 => [1, 1],
        n if h > w => [n as u32, 1],
        n => [2, (n as u32).div_ceil(2)],
    };
    let [w, h] = [w, h].map(f64::from);
    let (across, down) = (w * f64::from(tiles[0]), h * f64::from(tiles[1]));
    let small = (768.0 / across.max(down)).min(1.0);
    (tiles, [w, h].map(|s| (s * small).floor().max(1.0) as u32))
}

struct Sheet {
    across: u32,
    tile: [u32; 2],
    size: [u32; 2],
    pixels: Vec<u8>,
}

impl Sheet {
    fn new([across, down]: [u32; 2], tile: [u32; 2]) -> Sheet {
        let size = [(across, tile[0]), (down, tile[1])].map(|(n, side)| n * (side + GAP) - GAP);
        Sheet {
            across,
            tile,
            size,
            pixels: vec![255; size[0] as usize * size[1] as usize * 4],
        }
    }

    fn put(&mut self, i: usize, from: &[u8], size: [u32; 2]) {
        let [tw, th] = self.tile;
        let (left, top) = (
            i as u32 % self.across * (tw + GAP),
            i as u32 / self.across * (th + GAP),
        );
        let small = shrink(from, size, self.tile);
        let row = tw as usize * 4;
        for (y, line) in small.chunks(row).enumerate().take(th as usize) {
            let to = ((top as usize + y) * self.size[0] as usize + left as usize) * 4;
            self.pixels[to..to + row].copy_from_slice(line);
        }
    }
}

/// A smaller copy, without opacity. See-through parts become grey.
pub fn shrink(from: &[u8], [w, h]: [u32; 2], [tw, th]: [u32; 2]) -> Vec<u8> {
    let part = |n: u32, of: u32, long: u32| {
        let at = |n: u32| (u64::from(n) * u64::from(long) / u64::from(of)) as usize;
        at(n)..at(n + 1).max(at(n) + 1)
    };
    let mut out = Vec::with_capacity(tw as usize * th as usize * 4);
    for y in 0..th {
        for x in 0..tw {
            let (mut sum, mut count) = ([0u32; 3], 0);
            for sy in part(y, th, h) {
                for sx in part(x, tw, w) {
                    let p = &from[(sy * w as usize + sx) * 4..][..4];
                    let a = u32::from(p[3]);
                    for (s, c) in sum.iter_mut().zip(p) {
                        *s += (u32::from(*c) * a + 128 * (255 - a)) / 255;
                    }
                    count += 1;
                }
            }
            out.extend(sum.map(|s| (s / count) as u8));
            out.push(255);
        }
    }
    out
}
