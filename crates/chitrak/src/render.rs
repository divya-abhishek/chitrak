//! Turns a scene file into a picture, a folder of numbered pictures, or a video.
use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use chitrak_draw::{Artist, Canvas};
use chitrak_encode::{QUALITY, VideoSpec, encode_nv12, to_nv12};
use chitrak_scene::{Color, Error};
use chitrak_world::{Choice, Gpu, Quality, World};

use crate::check::{self, Failure, SCENE_ERROR};

/// Exit codes from the brief. 1 is for a disk that cannot be written to.
const DISK_ERROR: u8 = 1;
const GPU_ERROR: u8 = 4;
const MEMORY_ERROR: u8 = 5;
const ENCODER_ERROR: u8 = 6;
const MAX_SIDE: u32 = chitrak_scene::MAX_SIDE as u32;
/// Memory that frames in progress may use together.
const MEMORY: u64 = 2 << 30;

pub struct Job<'a> {
    pub file: &'a Path,
    pub out: &'a Path,
    pub frame: Option<u32>,
    pub frames: Option<&'a str>,
    pub size: Option<&'a str>,
    pub set: &'a [(String, String)],
    pub allow: &'a [PathBuf],
    /// How often each 3D frame is drawn and averaged.
    pub quality: Quality,
    /// What draws 3D.
    pub device: &'a Choice,
    /// Keeps the opened graphics card for the next job on the same device.
    pub gpu: Option<&'a OnceLock<Gpu>>,
    /// Show the progress while working.
    pub show: bool,
    /// Told how many frames are done, and of how many. Answers whether to go on.
    pub progress: Option<&'a (dyn Fn(u32, u32) -> bool + Sync)>,
}

#[derive(serde::Serialize)]
pub struct Done {
    pub ok: bool,
    pub output: PathBuf,
    pub frames: u32,
    pub size: [u32; 2],
    pub seconds: f64,
    pub notes: Vec<String>,
}

pub(crate) fn fail(code: u8, message: impl Into<String>, fix: impl Into<String>) -> Failure {
    Failure {
        code,
        errors: vec![Error::new(0, message, fix)],
    }
}

#[derive(PartialEq)]
enum Kind {
    Picture,
    Folder,
    Video,
}

pub fn run(job: &Job) -> Result<Done, Failure> {
    let start = Instant::now();
    let shown = job.out.display();
    let kind = match job
        .out
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("png") => Kind::Picture,
        Some("mp4") => Kind::Video,
        None => Kind::Folder,
        Some(other) => {
            return Err(fail(
                SCENE_ERROR,
                format!("{shown}: .{other} files cannot be made"),
                "End the name with .mp4 for video or .png for one picture, or give a folder name for numbered pictures",
            ));
        }
    };
    let parent = job
        .out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(fail(
            SCENE_ERROR,
            format!("the folder {} does not exist", parent.display()),
            "Create it first, or check its spelling",
        ));
    }
    if kind != Kind::Folder && job.out.is_dir() {
        return Err(fail(
            SCENE_ERROR,
            format!("{shown} is a folder"),
            "Choose another name for the file",
        ));
    }

    if kind == Kind::Video && check::is_svg(job.file) {
        let name = job.file.file_name().unwrap_or_default().to_string_lossy();
        return Err(fail(
            SCENE_ERROR,
            "an SVG file does not move, so it cannot become a video by itself",
            format!("Name the output .png, or animate it in a scene with: image \"{name}\""),
        ));
    }

    let asked = job.size.map(|text| sides(text, [1920, 1080])).transpose()?;
    let check::Open {
        artist,
        stage,
        used,
    } = check::open(job.file, job.set, job.allow, asked)?;
    if let Ok(full) = job.out.canonicalize()
        && used.contains(&full)
    {
        return Err(fail(
            SCENE_ERROR,
            format!("{shown} is used by the scene and would be overwritten"),
            "Choose another output name",
        ));
    }
    let frames = range(job, &kind, artist.frames())?;
    if kind == Kind::Folder
        && let Ok(folder) = job.out.canonicalize()
        && let Some(own) = used.iter().find(|f| {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            f.parent() == Some(&folder) && frame_number(&name).is_some_and(|n| frames.contains(&n))
        })
    {
        return Err(fail(
            SCENE_ERROR,
            format!(
                "{} in {shown} is used by the scene and would be overwritten",
                own.file_name().unwrap_or_default().to_string_lossy()
            ),
            "Choose another folder",
        ));
    }
    let size = size(job.size, artist.scene().size)?;
    let mut notes = vec![];
    let own = OnceLock::new();
    let wanted: Vec<u32> = frames.clone().collect();
    let open = check::Open {
        artist,
        stage,
        used,
    };
    let gpu = job.gpu.unwrap_or(&own);
    let film = film(
        open,
        size,
        &wanted,
        job.quality,
        job.device,
        gpu,
        &mut notes,
    )?;
    match kind {
        Kind::Picture => {
            let rgba = film.frame(frames.start, &mut film.artist.canvas_at(size))?;
            let data = png(&film.artist, size, rgba)?;
            save(job.out, |part| {
                std::fs::write(part, &data).map_err(|e| disk(job.out, e))
            })?;
        }
        Kind::Folder => folder(job, &film, frames.clone())?,
        Kind::Video => {
            if size.iter().any(|s| s % 2 != 0) {
                return Err(fail(
                    SCENE_ERROR,
                    format!(
                        "MP4 video needs an even width and height, not {}x{}",
                        size[0], size[1]
                    ),
                    "Change the size in the scene, or choose one with --size",
                ));
            }
            if see_through(&film.artist) {
                notes.push("MP4 cannot be transparent, so the scene is on black. Give a folder name instead of a file for transparent PNG pictures.".to_string());
            }
            save(job.out, |part| video(job, part, &film, frames.clone()))?;
        }
    }
    Ok(Done {
        ok: true,
        output: job.out.to_path_buf(),
        frames: frames.len() as u32,
        size,
        seconds: start.elapsed().as_secs_f64(),
        notes,
    })
}

pub(crate) fn gpu_failed(e: String) -> Failure {
    if e.contains("out of memory") {
        let fix = "Try a smaller --size, or --device cpu";
        return fail(MEMORY_ERROR, "the graphics card is out of memory", fix);
    }
    let fix = "Try --device cpu, or run chitrak doctor to test every device";
    fail(GPU_ERROR, e, fix)
}

/// Prepares everything that draws `frames`. Opens a graphics card only for 3D.
pub(crate) fn film(
    open: check::Open,
    size: [u32; 2],
    frames: &[u32],
    quality: Quality,
    device: &Choice,
    gpu: &OnceLock<Gpu>,
    notes: &mut Vec<String>,
) -> Result<Film, Failure> {
    let check::Open { artist, stage, .. } = open;
    let world = match stage {
        Some(stage) if frames.iter().any(|n| artist.shows_world(*n)) => {
            notes.extend_from_slice(stage.notes());
            let gpu = match gpu.get() {
                Some(gpu) => gpu,
                None => {
                    let opened = Gpu::open(device).map_err(gpu_failed)?;
                    gpu.get_or_init(|| opened)
                }
            };
            notes.push(format!("{} drew the 3D part.", gpu.name()));
            if gpu.is_software() && *device == Choice::Auto {
                notes.push(
                    "No graphics card was found, so the processor drew it, which is slower.".into(),
                );
            }
            let world = World::from_stage(stage, gpu, size, quality).map_err(gpu_failed)?;
            Some(Mutex::new(world))
        }
        _ => None,
    };
    Ok(Film {
        artist,
        world,
        size,
    })
}

/// Everything that draws frames.
pub(crate) struct Film {
    pub artist: Artist,
    /// One frame at a time: the graphics card is shared.
    pub world: Option<Mutex<World>>,
    pub size: [u32; 2],
}

impl Film {
    /// The 3D part of a frame, if it has one.
    pub fn world(&self, n: u32) -> Result<Option<Vec<u8>>, Failure> {
        let world = self.world.as_ref().filter(|_| self.artist.shows_world(n));
        world
            .map(|w| w.lock().unwrap_or_else(PoisonError::into_inner).draw(n))
            .transpose()
            .map_err(gpu_failed)
    }

    pub fn frame(&self, n: u32, canvas: &mut Canvas) -> Result<Vec<u8>, Failure> {
        guarded(|| {
            let picture = self.world(n)?;
            Ok(self.artist.draw(n, canvas, picture.as_deref()))
        })
    }
}

fn range(job: &Job, kind: &Kind, count: u32) -> Result<Range<u32>, Failure> {
    let last = count - 1;
    let outside = |n| {
        fail(
            SCENE_ERROR,
            format!("frame {n} is not in this scene"),
            format!("Use a frame from 0 to {last}"),
        )
    };
    if let Some(n) = job.frame {
        return if n < count {
            Ok(n..n + 1)
        } else {
            Err(outside(n))
        };
    }
    let Some(text) = job.frames else {
        return Ok(if *kind == Kind::Picture {
            0..1
        } else {
            0..count
        });
    };
    if *kind == Kind::Picture {
        return Err(fail(
            SCENE_ERROR,
            "one .png file cannot hold several frames",
            "Give a folder name instead, or use --frame for one frame",
        ));
    }
    let ends = text
        .split_once('-')
        .and_then(|(a, b)| Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?)));
    match ends {
        Some((a, b)) if a <= b && b < count => Ok(a..b + 1),
        Some((a, b)) if a <= b => Err(outside(b)),
        _ => Err(fail(
            SCENE_ERROR,
            format!("--frames {text} cannot be read"),
            format!("Write the first and last frame, such as --frames 0-{last}"),
        )),
    }
}

/// Reads `--size`. The size of the scene is only the example in an error.
fn sides(text: &str, [w, h]: [u32; 2]) -> Result<[u32; 2], Failure> {
    let Some([a, b]) = text
        .split_once('x')
        .and_then(|(a, b)| Some([a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?]))
    else {
        return Err(fail(
            SCENE_ERROR,
            format!("--size {text} cannot be read"),
            format!("Write it like this: --size {w}x{h}"),
        ));
    };
    if a == 0 || b == 0 || a > MAX_SIDE || b > MAX_SIDE {
        return Err(fail(
            SCENE_ERROR,
            format!("the size {a}x{b} is not possible"),
            format!("Use sides from 1 to {MAX_SIDE} pixels"),
        ));
    }
    Ok([a, b])
}

fn size(asked: Option<&str>, [w, h]: [u32; 2]) -> Result<[u32; 2], Failure> {
    let Some(text) = asked else { return Ok([w, h]) };
    let [a, b] = sides(text, [w, h])?;
    let same = (f64::from(a) * f64::from(h) / f64::from(w)).round();
    // Even sides for video may need one pixel more or less.
    if (f64::from(b) - same).abs() > 1.0 {
        // Video needs even sides, so suggest one that works for everything.
        let even = (same / 2.0).round().max(1.0) * 2.0;
        let same = if a % 2 == 0 { even } else { same };
        return Err(fail(
            SCENE_ERROR,
            format!("{a}x{b} has another shape than the scene, which is {w}x{h}"),
            format!("Use --size {a}x{same}, or change the size in the scene"),
        ));
    }
    Ok([a, b])
}

pub(crate) fn see_through(artist: &Artist) -> bool {
    let Color([.., opacity]) = artist.scene().background;
    opacity < 255
}

pub(crate) fn disk(path: &Path, e: impl std::fmt::Display) -> Failure {
    fail(
        DISK_ERROR,
        format!("cannot write {}: {e}", path.display()),
        "Check that the disk has space, that you may write there, and that no other program has the file open",
    )
}

/// Writes under another name first, so that a failed render never damages an earlier file.
pub(crate) fn save(
    out: &Path,
    write: impl FnOnce(&Path) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let part = reserve(out).map_err(|e| disk(out, e))?;
    let done = write(&part).and_then(|()| std::fs::rename(&part, out).map_err(|e| disk(out, e)));
    if done.is_err() {
        // Nothing to remove is fine: the error is told anyway.
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// A new, empty file next to `out`. Its name was free, so it belongs to this render alone.
fn reserve(out: &Path) -> std::io::Result<PathBuf> {
    for n in 0.. {
        let mut part = out.as_os_str().to_owned();
        part.push(format!(".{}-{n}.part", std::process::id()));
        let part = PathBuf::from(part);
        match std::fs::File::create_new(&part) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
            Ok(_) => return Ok(part),
        }
    }
    unreachable!("one of the names is free")
}

/// The number in a name such as frame-00012.png. Windows takes FRAME-00012.PNG for the same file.
fn frame_number(name: &str) -> Option<u32> {
    let name = name.to_lowercase();
    let digits = name.strip_prefix("frame-")?.strip_suffix(".png")?;
    digits.parse().ok()
}

/// Runs code of the drawing libraries. If a damaged file makes it panic, that is an error like others.
pub(crate) fn guarded<T>(work: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err(fail(
            SCENE_ERROR,
            "this scene cannot be drawn: one of its files may be damaged",
            "Leave out one font, picture or model after another to find it. Please report it as a bug",
        ))
    })
}

pub(crate) fn png(artist: &Artist, [w, h]: [u32; 2], rgba: Vec<u8>) -> Result<Vec<u8>, Failure> {
    let mut out = vec![];
    let clear = see_through(artist);
    let mut write = || -> Result<(), png::EncodingError> {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(if clear {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        });
        e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        e.set_compression(png::Compression::Fast);
        let mut e = e.write_header()?;
        if clear {
            e.write_image_data(&rgba)?;
        } else {
            let rgb: Vec<u8> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|[r, g, b, _]| [*r, *g, *b])
                .collect();
            e.write_image_data(&rgb)?;
        }
        e.finish()
    };
    write().map_err(|e| {
        fail(
            DISK_ERROR,
            format!("the PNG could not be made: {e}"),
            "Try a smaller --size",
        )
    })?;
    Ok(out)
}

fn folder(job: &Job, film: &Film, frames: Range<u32>) -> Result<(), Failure> {
    let name = |n: u32| format!("frame-{n:05}.png");
    if job.out.exists() {
        let old = std::fs::read_dir(job.out).map_err(|e| disk(job.out, e))?;
        let mut old: Vec<String> = old
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        old.sort();
        // Frames of an earlier, longer render would become part of this film.
        if let Some(extra) = old
            .iter()
            .find(|f| frame_number(f).is_some_and(|n| !frames.contains(&n)))
        {
            return Err(fail(
                SCENE_ERROR,
                format!(
                    "{} already holds {extra}, which is not part of this render",
                    job.out.display()
                ),
                "Choose a new folder, or delete the old pictures",
            ));
        }
    } else {
        std::fs::create_dir(job.out).map_err(|e| disk(job.out, e))?;
    }
    let make = |n, rgba| {
        let path = job.out.join(name(n));
        let data = png(&film.artist, film.size, rgba)?;
        // Under another name first: a picture is whole or not there.
        save(&path, |part| {
            std::fs::write(part, &data).map_err(|e| disk(&path, e))
        })
    };
    in_order(job, film, frames.clone(), make, |next| {
        frames.clone().try_for_each(|_| next()?)
    })
}

fn video(job: &Job, path: &Path, film: &Film, frames: Range<u32>) -> Result<(), Failure> {
    let artist = &film.artist;
    let [width, height] = film.size;
    let [fps_num, fps_den] = artist.scene().fps;
    let spec = VideoSpec {
        width,
        height,
        fps_num,
        fps_den,
        quality: QUALITY,
    };
    let clear = see_through(artist);
    let make = |_, mut rgba: Vec<u8>| {
        if clear {
            for p in rgba.as_chunks_mut::<4>().0 {
                let a = u32::from(p[3]);
                *p = [0, 1, 2, 3].map(|i| ((u32::from(p[i]) * a + 127) / 255) as u8);
            }
        }
        to_nv12(&rgba, width as usize)
    };
    in_order(job, film, frames.clone(), make, |next| {
        let mut stopped = None;
        let done = encode_nv12(path, spec, frames.len() as u32, &mut |_| {
            next().map_err(|f| {
                let message = f.errors[0].message.clone();
                stopped = Some(f);
                message
            })
        });
        if let Some(why) = stopped {
            return Err(why);
        }
        done.map_err(|e| {
            let other = "make PNG pictures by giving a folder name";
            let fix = if width.min(height) < 64 {
                format!("Use a size of at least 64x64, or {other}")
            } else if f64::from(fps_num) / f64::from(fps_den) > 120.0 {
                format!("Use a lower fps, such as 60, or {other}")
            } else {
                format!("Try another --size, or {other}")
            };
            fail(ENCODER_ERROR, e, fix)
        })
    })
}

struct Queue<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

struct State<T> {
    ready: BTreeMap<u32, Result<T, Failure>>,
    /// The frame that is needed next.
    next: u32,
    stop: bool,
}

impl<T> Queue<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Stops the other threads when one ends early, so that none waits for ever.
struct StopAtEnd<'a, T>(&'a Queue<T>, bool);

impl<T> Drop for StopAtEnd<'_, T> {
    fn drop(&mut self) {
        if self.1 || std::thread::panicking() {
            self.0.lock().stop = true;
            self.0.changed.notify_all();
        }
    }
}

/// Draws frames on all processor threads and hands them to `consume` in order.
fn in_order<T: Send>(
    job: &Job,
    film: &Film,
    frames: Range<u32>,
    make: impl Fn(u32, Vec<u8>) -> T + Sync,
    consume: impl FnOnce(&mut dyn FnMut() -> Result<T, Failure>) -> Result<(), Failure>,
) -> Result<(), Failure> {
    // A thread holds its drawing, the finished pixels, and up to two frames that wait.
    let (artist, size) = (&film.artist, film.size);
    let each = u64::from(size[0]) * u64::from(size[1]) * 4 * 4;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    let threads = cores.min(MEMORY / each).min(frames.len() as u64).max(1) as u32;
    let queue = Queue {
        state: Mutex::new(State {
            ready: BTreeMap::new(),
            next: frames.start,
            stop: false,
        }),
        changed: Condvar::new(),
    };
    let claim = AtomicU32::new(frames.start);
    let worker = || {
        let _guard = StopAtEnd(&queue, false);
        let mut canvas: Option<Canvas> = None;
        loop {
            let n = claim.fetch_add(1, Ordering::Relaxed);
            if n >= frames.end {
                return;
            }
            let mut state = queue.lock();
            while !state.stop && n >= state.next + threads * 2 {
                state = queue
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.stop {
                return;
            }
            drop(state);
            let canvas = canvas.get_or_insert_with(|| artist.canvas_at(size));
            let done = film.frame(n, canvas).map(|rgba| make(n, rgba));
            queue.lock().ready.insert(n, done);
            queue.changed.notify_all();
        }
    };
    let show = job.show && std::io::stderr().is_terminal();
    let result = std::thread::scope(|s| {
        let _guard = StopAtEnd(&queue, true);
        for _ in 0..threads {
            s.spawn(worker);
        }
        let mut told = Instant::now();
        let mut next = || {
            let mut state = queue.lock();
            if let Some(tell) = job.progress
                && !tell(state.next - frames.start, frames.len() as u32)
            {
                return Err(fail(DISK_ERROR, "stopped", "Render it again when you like"));
            }
            loop {
                let n = state.next;
                if let Some(frame) = state.ready.remove(&n) {
                    state.next += 1;
                    drop(state);
                    queue.changed.notify_all();
                    if show && told.elapsed().as_millis() > 250 {
                        told = Instant::now();
                        eprint!("\r{} of {} frames ", n + 1 - frames.start, frames.len());
                    }
                    return frame;
                }
                if state.stop {
                    return Err(fail(
                        DISK_ERROR,
                        "drawing stopped unexpectedly",
                        "Please report this scene as a bug",
                    ));
                }
                state = queue
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        consume(&mut next)
    });
    if show {
        eprint!("\r{:30}\r", "");
    }
    result
}
