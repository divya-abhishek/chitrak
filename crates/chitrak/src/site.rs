//! What the local page shows and does: the start page and `preview`.
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use chitrak_draw::Canvas;
use chitrak_scene::{Error, Field, fields, fill};
use chitrak_world::{Choice, Gpu, Quality, World};
use serde_json::{Value, json};

use crate::APP;
use crate::check::{self, Failure, SCENE_ERROR};
use crate::http::{Body, Reply, Request, Server};
use crate::render::{self, Film, disk, fail, gpu_failed, png, save, see_through};
use crate::templates::{self, SCENE};

/// The longest side of the picture on the page.
const PREVIEW: f64 = 960.0;
const MAX_JSON: u64 = 1 << 20;
const MAX_UPLOAD: u64 = 512 << 20;
/// How often a broken scene is tried again, because a missing file may have arrived.
const RETRY: Duration = Duration::from_secs(2);

pub struct Options {
    pub allow: Vec<PathBuf>,
    pub device: Choice,
    /// Show the page in the browser.
    pub browser: bool,
}

/// A scene that is ready to be drawn for the page.
struct Shown {
    film: Film,
    canvases: Mutex<Vec<Canvas>>,
    notes: Vec<String>,
    /// Whether it has a 3D part.
    world: bool,
    used: Vec<PathBuf>,
}

type Values = Vec<(String, String)>;
type Stamps = Vec<(PathBuf, Option<(SystemTime, u64)>)>;

struct Project {
    name: String,
    file: PathBuf,
    /// New values for `let` lines that are not saved in the scene.
    set: Values,
    shown: Option<Arc<Shown>>,
    fields: Vec<Field>,
    /// The fields as the file has them, without `set`.
    saved: Vec<Field>,
    errors: Vec<Error>,
    /// The files on the disk when they were read.
    stamps: Stamps,
    read: Instant,
}

struct Rendering {
    project: String,
    status: &'static str,
    done: u32,
    total: u32,
    output: PathBuf,
    errors: Vec<Error>,
    seconds: f64,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    project: Option<Project>,
    /// Goes up whenever the picture may have changed.
    version: u64,
    rendering: Option<Rendering>,
    /// Values that do not fit the project yet, such as words in letters its font lacks.
    /// They are tried again with every change.
    refused: Values,
}

struct Site {
    /// Where the start page keeps its projects. `preview` has none and never changes a scene.
    folder: Option<PathBuf>,
    options: Options,
    state: Mutex<State>,
    /// Held while the project is read or changed. `state` is only held for moments.
    busy: Mutex<()>,
    gpu: Mutex<Option<Gpu>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows one scene, and shows it again whenever it is saved.
pub fn preview(file: &Path, options: Options) -> Result<(), Failure> {
    let full = file.canonicalize().map_err(|_| {
        let message = format!("the file {} was not found", file.display());
        fail(
            check::MISSING_FILE,
            message,
            "Check its spelling and folder",
        )
    })?;
    let site = Site::new(None, options);
    let name = full.file_name().unwrap_or_default().to_string_lossy();
    {
        let _busy = lock(&site.busy);
        site.show(name.into_owned(), full);
    }
    site.run()
}

/// Shows the start page, which keeps its projects in this folder.
pub fn start(folder: &Path, options: Options) -> Result<(), Failure> {
    std::fs::create_dir_all(folder).map_err(|e| disk(folder, e))?;
    let folder = folder.canonicalize().map_err(|e| disk(folder, e))?;
    Site::new(Some(folder), options).run()
}

fn stamp(files: &[PathBuf]) -> Stamps {
    let of = |f: &PathBuf| {
        let m = std::fs::metadata(f).ok()?;
        Some((m.modified().ok()?, m.len()))
    };
    files.iter().map(|f| (f.clone(), of(f))).collect()
}

/// A path as people know it. Windows adds `\\?\` to a full path.
fn plain(path: &Path) -> String {
    let shown = path.display().to_string();
    shown.strip_prefix(r"\\?\").unwrap_or(&shown).to_string()
}

/// `name`, or `name (2)` and so on when there is one already.
fn free(folder: &Path, name: &str, end: &str) -> PathBuf {
    let first = folder.join(format!("{name}{end}"));
    let more = (2..).map(|n| folder.join(format!("{name} ({n}){end}")));
    let mut all = std::iter::once(first).chain(more);
    all.find(|p| !p.exists()).unwrap_or_default()
}

/// The last part of the name of a dropped file, without anything that means something in a path.
fn safe_name(name: &str) -> Option<(String, String)> {
    let last = name.rsplit(['/', '\\']).next()?;
    let good = |c: &char| c.is_alphanumeric() || " -_.()".contains(*c);
    let last: String = last.chars().filter(good).collect();
    let (stem, end) = last.rsplit_once('.')?;
    let stem: String = stem.chars().take(60).collect();
    let stem = stem.trim_matches([' ', '.']);
    // Windows keeps names such as CON and LPT1 for devices, whatever follows the first dot.
    let device = stem.split('.').next().unwrap_or("").trim().to_lowercase();
    let numbered = ["com", "lpt"].iter().any(|d| {
        device
            .strip_prefix(d)
            .is_some_and(|n| n.chars().count() == 1)
    });
    let stem = if stem.is_empty()
        || numbered
        || ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&device.as_str())
    {
        format!("file {stem}").trim().to_string()
    } else {
        stem.to_string()
    };
    Some((stem, end.to_lowercase()))
}

fn window(program: &str, argument: &str) -> std::io::Result<()> {
    std::process::Command::new(program)
        .arg(argument)
        .spawn()
        .map(|_| ())
}

/// Opens a folder of ours, or our own address in the browser.
fn open_outside(what: &str) -> std::io::Result<()> {
    if cfg!(windows) {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        window(&format!(r"{system}\explorer.exe"), what)
    } else if cfg!(target_os = "macos") {
        window("/usr/bin/open", what)
    } else {
        window("xdg-open", what)
    }
}

impl Site {
    fn new(folder: Option<PathBuf>, options: Options) -> Site {
        Site {
            folder,
            options,
            state: Mutex::default(),
            busy: Mutex::default(),
            gpu: Mutex::default(),
        }
    }

    fn run(self) -> Result<(), Failure> {
        let server = Server::open().map_err(|e| {
            let fix = "Close programs that block local connections, then try again";
            fail(1, format!("the local page cannot be opened: {e}"), fix)
        })?;
        let address = server.address();
        // Nobody has to read this: a closed output must not stop the page.
        let _ = write!(
            std::io::stdout(),
            "Open this page in your browser if it does not open by itself:\n{address}\n\
             It works only on this computer. Close this window to stop {APP}.\n"
        );
        if self.options.browser {
            // The address is on the screen for when this fails.
            let _ = open_outside(&address);
        }
        let site = Arc::new(self);
        let watched = site.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                watched.watch();
            }
        });
        let starts = site.folder.is_some();
        let limit = move |path: &str| match path {
            "file" if starts => MAX_UPLOAD,
            _ => MAX_JSON,
        };
        server.run(limit, move |r| {
            site.answer(r)
                .unwrap_or_else(|f| Reply::json(400, &json!({ "errors": f.errors })))
        });
        Ok(())
    }

    /// Reads the scene again after somebody saved it.
    fn watch(&self) {
        let _busy = lock(&self.busy);
        let (file, name, set, saved, changed) = {
            let state = lock(&self.state);
            let Some(p) = &state.project else { return };
            let files: Vec<_> = p.stamps.iter().map(|(f, _)| f.clone()).collect();
            let changed = stamp(&files) != p.stamps;
            if !changed && (p.errors.is_empty() || p.read.elapsed() < RETRY) {
                return;
            }
            let (name, set, saved) = (p.name.clone(), p.set.clone(), p.saved.clone());
            (p.file.clone(), name, set, saved, changed)
        };
        let set = keep(&file, set, &saved);
        let loaded = self.load(&file, &set);
        if changed || loaded.is_ok() {
            self.put(name, file, set, loaded);
        } else if let Some(p) = &mut lock(&self.state).project {
            p.read = Instant::now();
        }
    }

    /// Loads everything a scene needs and gets it ready to be drawn in the size of the page.
    fn load(&self, file: &Path, set: &[(String, String)]) -> Result<Shown, Failure> {
        let open = check::open(file, set, &self.options.allow, None)?;
        let [w, h] = open.artist.scene().size.map(f64::from);
        let scale = (PREVIEW / w.max(h)).min(1.0);
        let size = [w, h].map(|s| (s * scale).round().max(1.0) as u32);
        let mut notes = vec![];
        let world = match open.stage {
            Some(stage) => {
                notes.extend_from_slice(stage.notes());
                let mut gpu = lock(&self.gpu);
                let gpu = match &mut *gpu {
                    Some(gpu) => gpu,
                    none => none.insert(Gpu::open(&self.options.device).map_err(gpu_failed)?),
                };
                if gpu.is_software() {
                    notes.push(
                        "The processor draws the 3D part, which is slower than a graphics card."
                            .into(),
                    );
                }
                let world = World::from_stage(stage, gpu, size, Quality::Draft);
                Some(Mutex::new(world.map_err(gpu_failed)?))
            }
            None => None,
        };
        Ok(Shown {
            world: world.is_some(),
            film: Film {
                artist: open.artist,
                world,
                size,
            },
            canvases: Mutex::default(),
            notes,
            used: open.used,
        })
    }

    /// Makes this the project on the page. `busy` must be held.
    fn show(&self, name: String, file: PathBuf) {
        let loaded = self.load(&file, &[]);
        {
            let mut state = lock(&self.state);
            state.project = None;
            state.refused.clear();
        }
        self.put(name, file, vec![], loaded);
    }

    fn put(&self, name: String, file: PathBuf, set: Values, loaded: Result<Shown, Failure>) {
        let text = match file.extension() {
            Some(e) if e == "scene" => std::fs::read_to_string(&file).unwrap_or_default(),
            _ => String::new(),
        };
        let saved = fields(&text);
        let fields = fields(&fill(&text, &set).unwrap_or(text));
        let mut state = lock(&self.state);
        let old = state.project.take();
        let (shown, errors) = match loaded {
            Ok(shown) => (Some(Arc::new(shown)), vec![]),
            // The last good picture stays.
            Err(f) => (old.and_then(|p| p.shown), f.errors),
        };
        let mut used = shown.as_ref().map_or(vec![], |s| s.used.clone());
        if !used.contains(&file) {
            used.push(file.clone());
        }
        state.version += 1;
        state.project = Some(Project {
            name,
            stamps: stamp(&used),
            file,
            set,
            shown,
            fields,
            saved,
            errors,
            read: Instant::now(),
        });
    }

    /// Refuses a change that was made on a page showing another project.
    fn same(&self, r: &Request) -> Result<(), Failure> {
        let state = lock(&self.state);
        let now = state.project.as_ref().map_or("", |p| &p.name);
        match r.query("project") {
            Some(name) if name != now => {
                let now = if now.is_empty() {
                    "the list of projects"
                } else {
                    now
                };
                Err(fail(
                    SCENE_ERROR,
                    format!("another page of chitrak has opened {now}"),
                    format!("Open {name} again. Use one page at a time"),
                ))
            }
            _ => Ok(()),
        }
    }

    fn answer(self: &Arc<Site>, r: &Request) -> Result<Reply, Failure> {
        let done = || Reply::json(200, &json!({ "ok": true }));
        let bad = |message: &str| fail(SCENE_ERROR, message, "");
        if !r.post {
            let picture = r.path.strip_prefix("template/");
            let picture = picture.and_then(|p| p.strip_suffix(".png"));
            return Ok(match (r.path.as_str(), picture) {
                (_, Some(name)) => Reply::ok("image/png", templates::find(name)?.picture),
                ("", _) => Reply::ok("text/html; charset=utf-8", include_str!("page/page.html")),
                ("page.css", _) => {
                    Reply::ok("text/css; charset=utf-8", include_str!("page/page.css"))
                }
                ("page.js", _) => Reply::ok(
                    "text/javascript; charset=utf-8",
                    include_str!("page/page.js"),
                ),
                ("icon.svg", _) => Reply::ok("image/svg+xml", include_str!("page/icon.svg")),
                ("state", _) => Reply::json(200, &self.state()),
                ("frame", _) => {
                    let n = r.query("n").and_then(|n| n.parse().ok());
                    let n = n.ok_or_else(|| bad("the frame number is missing"))?;
                    Reply::ok("image/png", self.frame(n)?)
                }
                ("result", _) => self.result()?,
                _ => Reply::error(404, "there is nothing here"),
            });
        }
        if r.path == "file" {
            self.upload(r)?;
            return Ok(done());
        }
        let sent: Value = serde_json::from_slice(&r.body)
            .map_err(|_| bad("the page sent something unreadable"))?;
        let word = |name: &str| sent[name].as_str().unwrap_or("").to_string();
        match r.path.as_str() {
            "set" => {
                let _busy = lock(&self.busy);
                self.same(r)?;
                let sent = sent.as_object().ok_or_else(|| bad("no values were sent"))?;
                let text = |(k, v): (&String, &Value)| Some((k.clone(), v.as_str()?.to_string()));
                let set = sent.iter().map(text).collect::<Option<Values>>();
                self.set(set.ok_or_else(|| bad("a value is not text"))?, true)?;
            }
            "new" => self.create(&word("template"))?,
            "open" => {
                let folder = self.starts()?;
                let name = word("project");
                if !self.projects().contains(&name) {
                    return Err(bad("there is no such project"));
                }
                let _busy = lock(&self.busy);
                let file = folder.join(&name).join(SCENE);
                self.show(name, file);
            }
            "close" => {
                self.starts()?;
                let _busy = lock(&self.busy);
                self.same(r)?;
                lock(&self.state).project = None;
            }
            "render" => {
                self.same(r)?;
                let quality = match word("quality").as_str() {
                    "draft" => Quality::Draft,
                    _ => Quality::Final,
                };
                self.render(quality)?;
            }
            "stop" => {
                if let Some(r) = &lock(&self.state).rendering {
                    r.stop.store(true, Ordering::Relaxed);
                }
            }
            "folder" => {
                let file = lock(&self.state).project.as_ref().map(|p| p.file.clone());
                let file = file.ok_or_else(|| bad("no project is open"))?;
                let folder = file.parent().unwrap_or(&file);
                open_outside(&plain(folder)).map_err(|e| disk(folder, e))?;
            }
            _ => return Ok(Reply::error(404, "there is nothing here")),
        }
        Ok(done())
    }

    /// The folder of the start page, or why this page has none.
    fn starts(&self) -> Result<&Path, Failure> {
        self.folder.as_deref().ok_or_else(|| {
            let message = "preview only shows a scene";
            fail(SCENE_ERROR, message, "Change it in your editor")
        })
    }

    /// Every project, the newest first.
    fn projects(&self) -> Vec<String> {
        let Some(list) = self.folder.as_ref().and_then(|f| std::fs::read_dir(f).ok()) else {
            return vec![];
        };
        let mut all: Vec<(SystemTime, String)> = list
            .flatten()
            .filter_map(|f| {
                let changed = std::fs::metadata(f.path().join(SCENE)).ok()?.modified();
                Some((changed.ok()?, f.file_name().into_string().ok()?))
            })
            .collect();
        all.sort_by(|a, b| b.cmp(a));
        all.into_iter().map(|(_, name)| name).collect()
    }

    fn state(&self) -> Value {
        let projects = self.projects();
        let state = lock(&self.state);
        let project = state.project.as_ref().map(|p| {
            let mut all = json!({
                "name": p.name,
                "version": state.version,
                "fields": p.fields,
                "errors": p.errors,
                "notes": [],
                "refused": state.refused.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            });
            if let Some(s) = &p.shown {
                let scene = s.film.artist.scene();
                all["size"] = json!(scene.size);
                all["fps"] = json!(scene.fps);
                all["frames"] = json!(s.film.artist.frames());
                all["notes"] = json!(s.notes);
                all["world"] = json!(s.world);
                all["makes"] = json!(makes(s));
            }
            all
        });
        let rendering = state.rendering.as_ref().map(|r| {
            json!({
                "status": r.status,
                "project": r.project,
                "done": r.done,
                "total": r.total,
                "file": r.output.file_name().unwrap_or_default().to_string_lossy(),
                "folder": plain(r.output.parent().unwrap_or(&r.output)),
                "video": r.output.extension().is_some_and(|e| e == "mp4"),
                "errors": r.errors,
                "seconds": r.seconds,
            })
        });
        let known = templates::ALL.iter();
        let templates: Vec<Value> = known
            .filter(|_| self.folder.is_some())
            .map(|t| json!({ "name": t.name, "title": t.title, "about": t.about }))
            .collect();
        json!({
            "starts": self.folder.is_some(),
            "folder": self.folder.as_deref().map(plain),
            "templates": templates,
            "projects": projects,
            "project": project,
            "render": rendering,
        })
    }

    fn frame(&self, n: u32) -> Result<Vec<u8>, Failure> {
        let shown = lock(&self.state)
            .project
            .as_ref()
            .and_then(|p| p.shown.clone());
        let Some(shown) = shown else {
            return Err(fail(SCENE_ERROR, "there is no picture yet", ""));
        };
        let film = &shown.film;
        let last = film.artist.frames() - 1;
        if n > last {
            let fix = format!("Use a frame from 0 to {last}");
            return Err(fail(
                SCENE_ERROR,
                format!("frame {n} is not in this scene"),
                fix,
            ));
        }
        let kept = lock(&shown.canvases).pop();
        let mut canvas = kept.unwrap_or_else(|| film.artist.canvas_at(film.size));
        let rgba = film.frame(n, &mut canvas)?;
        lock(&shown.canvases).push(canvas);
        png(&film.artist, film.size, rgba)
    }

    /// Changes values. The start page saves them in the project. `busy` must be held.
    fn set(&self, new: Values, remember: bool) -> Result<(), Failure> {
        let (name, file, mut set) = {
            let state = lock(&self.state);
            let p = state.project.as_ref();
            let p = p.ok_or_else(|| fail(SCENE_ERROR, "no project is open", ""))?;
            (p.name.clone(), p.file.clone(), p.set.clone())
        };
        // Only a scene that can be drawn is kept.
        let mut others = lock(&self.state).refused.clone();
        others.retain(|(n, _)| !new.iter().any(|(m, _)| m == n));
        set.retain(|(n, _)| !new.iter().any(|(m, _)| m == n));
        set.extend(new.iter().cloned());
        let mut all = set.clone();
        all.retain(|(n, _)| !others.iter().any(|(m, _)| m == n));
        all.extend(others.iter().cloned());
        let mut shown = self.load(&file, &all);
        if shown.is_ok() {
            set = all;
            others.clear();
        } else if !others.is_empty() {
            shown = self.load(&file, &set);
        }
        if shown.is_err() {
            let empty = {
                let state = lock(&self.state);
                let fields = state.project.iter().flat_map(|p| &p.fields);
                let texts: Vec<_> = fields.filter(|f| f.kind == "text").collect();
                new.iter()
                    .any(|(n, v)| v.trim().is_empty() && texts.iter().any(|f| f.name == *n))
            };
            if empty {
                let fix = "Type at least one letter";
                shown = Err(fail(SCENE_ERROR, "this field is empty", fix));
            }
            if remember {
                others.extend(new);
            }
        }
        lock(&self.state).refused = others;
        let shown = shown?;
        if self.folder.is_some() {
            let text = std::fs::read_to_string(&file).map_err(|e| disk(&file, e))?;
            let text = fill(&text, &set).map_err(|e| Failure {
                code: SCENE_ERROR,
                errors: vec![e],
            })?;
            save(&file, |part| {
                std::fs::write(part, &text).map_err(|e| disk(&file, e))
            })?;
            set.clear();
        }
        self.put(name, file, set, Ok(shown));
        Ok(())
    }

    fn create(&self, template: &str) -> Result<(), Failure> {
        let folder = self.starts()?;
        let template = templates::find(template)?;
        let _busy = lock(&self.busy);
        let free = (1..).map(|n| format!("{} {n}", template.title));
        let name = free.into_iter().find(|n| !folder.join(n).exists());
        let name = name.unwrap_or_default();
        template.copy(&folder.join(&name))?;
        let file = folder.join(&name).join(SCENE);
        self.show(name, file);
        Ok(())
    }

    /// Puts a dropped file next to the scene and uses it.
    fn upload(&self, r: &Request) -> Result<(), Failure> {
        self.starts()?;
        let _busy = lock(&self.busy);
        self.same(r)?;
        let bad = |message: String, fix: &str| fail(SCENE_ERROR, message, fix);
        let (field, name) = (r.query("field"), r.query("name"));
        let (kind, home) = {
            let state = lock(&self.state);
            let p = state.project.as_ref();
            let p = p.ok_or_else(|| bad("no project is open".into(), ""))?;
            let found = p.fields.iter().find(|f| Some(&f.name) == field.as_ref());
            let kind = found.map_or("", |f| f.kind);
            (kind, p.file.parent().unwrap_or(&p.file).to_path_buf())
        };
        let ends: &[&str] = match kind {
            "image" => &["png", "jpg", "jpeg", "svg"],
            "model" => &["glb"],
            "font" => &["ttf", "otf"],
            _ => return Err(bad("this field does not take a file".into(), "")),
        };
        let (stem, end) = name
            .and_then(|n| safe_name(&n))
            .filter(|(_, end)| ends.contains(&end.as_str()))
            .ok_or_else(|| {
                let fix = format!("Use a file that ends in .{}", ends.join(", ."));
                bad("this kind of file cannot be used here".into(), &fix)
            })?;
        let end = format!(".{end}");
        let same = home.join(format!("{stem}{end}"));
        // The same file twice is one file.
        let known = std::fs::metadata(&same).is_ok_and(|m| m.len() == r.body.len() as u64)
            && std::fs::read(&same).is_ok_and(|old| old == r.body);
        let path = if known {
            same
        } else {
            free(&home, &stem, &end)
        };
        if !known {
            std::fs::write(&path, &r.body).map_err(|e| disk(&path, e))?;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let set = self.set(vec![(field.unwrap_or_default(), name.into_owned())], false);
        if set.is_err() && !known {
            // It was written a moment ago and nothing uses it.
            let _ = std::fs::remove_file(&path);
        }
        set
    }

    fn render(self: &Arc<Site>, quality: Quality) -> Result<(), Failure> {
        let mut state = lock(&self.state);
        if state
            .rendering
            .as_ref()
            .is_some_and(|r| r.status == "working")
        {
            let fix = "Wait until it is done, or stop it";
            return Err(fail(SCENE_ERROR, "a video is being made already", fix));
        }
        if !state.refused.is_empty() {
            let fix = "Change them, or the files they need";
            return Err(fail(SCENE_ERROR, "some fields have a mistake", fix));
        }
        let p = state.project.as_ref();
        let p = p.ok_or_else(|| fail(SCENE_ERROR, "no project is open", ""))?;
        let shown = p.shown.as_ref().filter(|_| p.errors.is_empty());
        let shown = shown.ok_or_else(|| {
            let fix = "Correct the mistakes in the scene first";
            fail(SCENE_ERROR, "this scene cannot be drawn", fix)
        })?;
        let home = p.file.parent().unwrap_or(&p.file).to_path_buf();
        let name = match self.folder {
            Some(_) => p.name.clone(),
            None => p
                .file
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        };
        let end = match makes(shown) {
            "video" => ".mp4",
            "picture" => ".png",
            _ => " pictures",
        };
        let output = free(&home, &name, end);
        let (file, set) = (p.file.clone(), p.set.clone());
        let total = shown.film.artist.frames();
        let stop = Arc::new(AtomicBool::new(false));
        let project = p.name.clone();
        state.rendering = Some(Rendering {
            project,
            status: "working",
            done: 0,
            total,
            output: output.clone(),
            errors: vec![],
            seconds: 0.0,
            stop: stop.clone(),
        });
        drop(state);
        let site = self.clone();
        std::thread::spawn(move || {
            // If drawing panics, the page must not wait for ever.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                site.make(&file, &set, quality, &output, &stop)
            }));
            let made = made.unwrap_or_else(|_| {
                let fix = "Please report this scene as a bug";
                Err(fail(1, "drawing stopped unexpectedly", fix))
            });
            if made.is_err() && output.is_dir() {
                // A folder of pictures that is not complete. Its name was free before.
                let _ = std::fs::remove_dir_all(&output);
            }
            if let Some(r) = &mut lock(&site.state).rendering {
                match made {
                    Ok(done) => (r.status, r.seconds) = ("done", done.seconds),
                    Err(_) if stop.load(Ordering::Relaxed) => r.status = "stopped",
                    Err(f) => (r.status, r.errors) = ("failed", f.errors),
                }
            }
        });
        Ok(())
    }

    fn make(
        &self,
        file: &Path,
        set: &[(String, String)],
        quality: Quality,
        output: &Path,
        stop: &AtomicBool,
    ) -> Result<render::Done, Failure> {
        let progress = |done, total| {
            if let Some(r) = &mut lock(&self.state).rendering {
                (r.done, r.total) = (done, total);
            }
            !stop.load(Ordering::Relaxed)
        };
        render::run(&render::Job {
            file,
            out: output,
            frame: None,
            frames: None,
            size: None,
            set,
            allow: &self.options.allow,
            quality,
            device: &self.options.device,
            gpu: None,
            show: false,
            progress: Some(&progress),
        })
    }

    /// The finished video.
    fn result(&self) -> Result<Reply, Failure> {
        let state = lock(&self.state);
        let video =
            |r: &&Rendering| r.status == "done" && r.output.extension().is_some_and(|e| e == "mp4");
        let Some(r) = state.rendering.as_ref().filter(video) else {
            return Ok(Reply::error(404, "there is no video yet"));
        };
        let file = File::open(&r.output).map_err(|e| {
            let message = format!("{} cannot be opened: {e}", plain(&r.output));
            fail(check::MISSING_FILE, message, "Render it again")
        })?;
        Ok(Reply {
            status: 200,
            kind: "video/mp4",
            body: Body::File(file),
        })
    }
}

/// The new values that still fit the scene, and whose lines nobody changed since.
fn keep(file: &Path, set: Values, saved: &[Field]) -> Values {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let now = fields(&text);
    let value = |all: &[Field], name: &str| {
        let found = all.iter().find(|f| f.name == name);
        found.map(|f| f.value.clone())
    };
    set.into_iter()
        .filter(|one| value(&now, &one.0) == value(saved, &one.0))
        .filter(|one| fill(&text, std::slice::from_ref(one)).is_ok())
        .collect()
}

/// What a scene becomes. MP4 cannot be transparent.
fn makes(shown: &Shown) -> &'static str {
    let artist = &shown.film.artist;
    match artist.frames() {
        1 => "picture",
        _ if see_through(artist) => "pictures",
        _ => "video",
    }
}
