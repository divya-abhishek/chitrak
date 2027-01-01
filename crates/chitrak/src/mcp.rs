//! Lets AI assistants use the program, over the Model Context Protocol on standard
//! input and output. Everything it reads and writes is inside one folder.
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use chitrak_scene::Error;
use chitrak_world::{Choice, Gpu, Quality};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

use crate::batch::safe;
use crate::check::{self, Failure, MISSING_FILE, SCENE_ERROR};
use crate::render::{self, Job, disk, fail};
use crate::{APP, inspect, report};

/// Files listed by `inspect` without a name.
const LISTED: usize = 200;
/// Longer scenes are not repeated by `inspect`.
const LONG: usize = 20_000;
/// A preview larger than this is made smaller, because clients refuse large answers.
const HEAVY: usize = 600_000;

struct Work {
    /// Without links.
    root: PathBuf,
    device: Choice,
    gpu: OnceLock<Gpu>,
    /// What this server has written, which it may write again.
    made: Mutex<HashSet<PathBuf>>,
    /// One job at a time.
    busy: Mutex<()>,
    /// The assistant is gone.
    over: AtomicBool,
}

#[derive(Clone)]
struct Server(Arc<Work>);

/// Serves until the input closes.
pub fn run(root: &Path, device: Choice) -> Result<(), Failure> {
    let full = root.canonicalize().ok().filter(|p| p.is_dir());
    let root = full.ok_or_else(|| {
        fail(
            MISSING_FILE,
            format!("the folder {} was not found", root.display()),
            "Check the folder after --root",
        )
    })?;
    let work = Arc::new(Work {
        root,
        device,
        gpu: OnceLock::new(),
        made: Mutex::default(),
        busy: Mutex::default(),
        over: AtomicBool::new(false),
    });
    let server = Server(work.clone());
    let broken = |e: String| fail(1, format!("the connection failed: {e}"), "Start it again");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| broken(e.to_string()))?;
    let done = runtime.block_on(async {
        let service = server.serve(rmcp::transport::stdio()).await;
        let service = service.map_err(|e| broken(e.to_string()))?;
        service.waiting().await.map_err(|e| broken(e.to_string()))
    });
    // A render that nobody waits for any more stops and removes its unfinished file.
    work.over.store(true, Ordering::Relaxed);
    for _ in 0..100 {
        if !matches!(
            work.busy.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    runtime.shutdown_background();
    done.map(|_| ())
}

fn tools() -> Vec<Tool> {
    let tool = |name: &'static str, about: &'static str, needs: Value, input: Value, hints| {
        let schema = json!({ "type": "object", "properties": input, "required": needs });
        let schema = schema.as_object().cloned().unwrap_or_default();
        Tool::new(name, about, schema).with_annotations(hints)
    };
    let hints = ToolAnnotations::new().open_world(false);
    let reads = hints.clone().read_only(true);
    let writes = hints.read_only(false).destructive(false);
    vec![
        tool(
            "check",
            "Find mistakes in a scene file. With text, saves it as the file first (kept: where the version from before is). Each mistake has a line and a fix. Read reference before writing a scene.",
            json!(["file"]),
            json!({
                "file": { "type": "string", "description": "Path in the working folder, ending in .scene (without text also .json, .glb, .gltf, .svg)" },
                "text": { "type": "string", "description": "The whole new scene" },
            }),
            writes.clone(),
        ),
        tool(
            "render",
            "Draw a scene, .glb or .svg. Returns a small preview (four moments, or one frame) and a report: text that is unreadable, overlapping or outside the picture, and objects never in view. With out, also makes the full file. Look at the preview without out first: it is quicker.",
            json!(["file"]),
            json!({
                "file": { "type": "string" },
                "out": { "type": "string", "description": "name.mp4 for video, name.png for one picture, or a folder name for numbered, possibly transparent PNGs" },
                "frame": { "type": "integer", "minimum": 0, "description": "Only this frame. The first is 0" },
                "size": { "type": "string", "description": "Size of out, such as 1280x720" },
                "quality": { "enum": ["draft", "final"], "description": "3D in out. Default final" },
                "set": { "type": "object", "additionalProperties": { "type": "string" }, "description": "New values for let lines" },
            }),
            writes,
        ),
        tool(
            "inspect",
            "List what a scene, model or picture file contains: sizes, let values, materials, animation clips, fonts, and the scene's text, also when it has mistakes. Without file: the files in the working folder.",
            json!([]),
            json!({ "file": { "type": "string" } }),
            reads.clone(),
        ),
        tool(
            "reference",
            "The scene language on one page.",
            json!([]),
            json!({ "page": { "enum": ["2d", "3d"], "description": "Default 2d. Read 3d too for models, cameras and lights" } }),
            reads,
        ),
    ]
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(APP, env!("CARGO_PKG_VERSION")))
            .with_instructions("Makes videos and pictures from scene files. Start with reference, write a scene with check, then look at it with render and correct what the report finds.")
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let work = self.0.clone();
        let stop = context.ct.clone();
        let done = tokio::task::spawn_blocking(move || {
            let args = Value::Object(request.arguments.unwrap_or_default());
            // Whatever goes wrong in a drawing library, the server goes on.
            let go_on = || !stop.is_cancelled() && !work.over.load(Ordering::Relaxed);
            render::guarded(|| work.call(&request.name, args, &go_on))
        });
        let done = done.await;
        let done = done.map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(match done {
            Ok(said) => said,
            Err(f) => refused(&f, Value::Null),
        }
        .into())
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    file: String,
    text: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderArgs {
    file: String,
    out: Option<String>,
    frame: Option<u32>,
    size: Option<String>,
    quality: Option<String>,
    #[serde(default)]
    set: BTreeMap<String, Value>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct InspectArgs {
    file: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceArgs {
    page: Option<String>,
}

fn args<T: serde::de::DeserializeOwned>(from: Value) -> Result<T, Failure> {
    serde_json::from_value(from).map_err(|e| {
        let fix = "Compare the call with the description of the tool";
        fail(SCENE_ERROR, format!("the arguments are wrong: {e}"), fix)
    })
}

type Answer = Result<CallToolResult, Failure>;

/// What is wrong, and what else helps to correct it.
fn refused(failure: &Failure, more: Value) -> CallToolResult {
    let mut said = json!({ "ok": false, "errors": failure.errors });
    if let (Some(said), Value::Object(more)) = (said.as_object_mut(), more) {
        said.extend(more);
    }
    CallToolResult::error(vec![text(&said)])
}

fn done(content: ContentBlock) -> Answer {
    Ok(CallToolResult::success(vec![content]))
}

fn text(v: &impl serde::Serialize) -> ContentBlock {
    ContentBlock::text(serde_json::to_string(v).unwrap_or_default())
}

impl Work {
    fn call(&self, tool: &str, input: Value, go_on: &(dyn Fn() -> bool + Sync)) -> Answer {
        let _busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        match tool {
            "check" => self.check(args(input)?),
            "render" => self.render(args(input)?, go_on),
            "inspect" => self.inspect(args(input)?),
            "reference" => {
                let args: ReferenceArgs = args(input)?;
                let page = match args.page.as_deref() {
                    None | Some("2d") => include_str!("../../../docs/language.md"),
                    Some("3d") => include_str!("../../../docs/language-3d.md"),
                    Some(other) => {
                        let what = format!("there is no page {other}");
                        return Err(fail(SCENE_ERROR, what, "Use 2d or 3d"));
                    }
                };
                done(ContentBlock::text(page))
            }
            _ => Err(fail(
                SCENE_ERROR,
                format!("there is no tool {tool}"),
                "Use check, render, inspect or reference",
            )),
        }
    }

    fn check(&self, a: CheckArgs) -> Answer {
        let (file, kept) = match a.text {
            Some(text) => self.write(&a.file, &text)?,
            None => (self.find(&a.file)?, None),
        };
        // The version from before this server, where there was one.
        let more = kept.map_or(json!({}), |k| json!({ "kept": self.short(&k) }));
        let open = match check::open(&file, &[], self.allowed(), None) {
            Ok(open) => open,
            Err(f) => return Ok(refused(&f, more)),
        };
        let notes = open.stage.as_ref().map_or(&[][..], |s| s.notes());
        let mut said = json!({ "ok": true, "file": self.short(&file), "notes": notes });
        if let (Some(said), Value::Object(more)) = (said.as_object_mut(), more) {
            said.extend(more);
        }
        done(text(&said))
    }

    fn render(&self, a: RenderArgs, go_on: &(dyn Fn() -> bool + Sync)) -> Answer {
        let file = self.find(&a.file)?;
        let quality = match a.quality.as_deref() {
            None | Some("final") => Quality::Final,
            Some("draft") => Quality::Draft,
            Some(other) => {
                let what = format!("there is no quality {other}");
                return Err(fail(SCENE_ERROR, what, "Use draft or final"));
            }
        };
        // Numbers without quotes are easy to mean and easy to read.
        let set: Vec<(String, String)> = a
            .set
            .into_iter()
            .map(|(name, v)| match v {
                Value::String(s) => (name, s),
                other => (name, other.to_string()),
            })
            .collect();
        let mut said = json!({ "ok": true });
        let mut only = a.frame;
        if let Some(name) = &a.out {
            let out = self.output(name)?;
            let done = render::run(&Job {
                file: &file,
                out: &out,
                frame: a.frame,
                frames: None,
                size: a.size.as_deref(),
                set: &set,
                allow: self.allowed(),
                quality,
                device: &self.device,
                gpu: Some(&self.gpu),
                show: false,
                progress: Some(&|_, _| go_on()),
            })?;
            self.made().insert(out.clone());
            said["output"] = json!(self.short(&out));
            said["frames"] = json!(done.frames);
            said["size"] = json!(done.size);
            said["seconds_to_make"] = json!((done.seconds * 10.0).round() / 10.0);
            said["notes"] = json!(done.notes);
            if out
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                only = only.or(Some(0));
            }
        }
        let open = check::open(&file, &set, self.allowed(), None)?;
        let count = open.artist.frames();
        if let Some(n) = only.filter(|n| *n >= count) {
            return Err(fail(
                SCENE_ERROR,
                format!("frame {n} is not in this scene"),
                format!("Use a frame from 0 to {}", count - 1),
            ));
        }
        let look = report::look(open, only, &self.device, &self.gpu)?;
        said["report"] = json!(look.report);
        let (mut size, mut pixels) = (look.size, look.pixels);
        let mut png = compact(size, &pixels)?;
        while png.len() > HEAVY && size[0].min(size[1]) > 100 {
            let smaller = size.map(|s| s * 3 / 4);
            pixels = report::shrink(&pixels, size, smaller);
            size = smaller;
            png = compact(size, &pixels)?;
        }
        Ok(CallToolResult::success(vec![
            text(&said),
            ContentBlock::image(base64(&png), "image/png"),
        ]))
    }

    fn inspect(&self, a: InspectArgs) -> Answer {
        let Some(name) = a.file else {
            let mut files = vec![];
            self.list(&self.root, 0, &mut files);
            files.sort();
            let more = files.len() > LISTED;
            files.truncate(LISTED);
            return done(text(&json!({ "ok": true, "files": files, "more": more })));
        };
        let file = self.find(&name)?;
        if let Some(data) = std::fs::read(&file).ok().filter(|_| !is_scene(&file)) {
            // Files that are used by a scene rather than drawn by themselves.
            if let Some(font) = chitrak_draw::font_facts(&data) {
                return done(text(&json!({ "ok": true, "font": font })));
            }
            if !check::is_svg(&file)
                && let Some(size) = chitrak_draw::picture_size(&data)
            {
                return done(text(&json!({ "ok": true, "picture_size": size })));
            }
        }
        let written = std::fs::read_to_string(&file).ok();
        let written = written.filter(|t| is_scene(&file) && t.len() <= LONG);
        let mut facts = match inspect::run(&file, self.allowed()) {
            Ok(facts) => json!(facts),
            // Without its text, nobody could repair it.
            Err(f) => {
                return Ok(refused(
                    &f,
                    written.map_or(Value::Null, |t| json!({ "text": t })),
                ));
            }
        };
        if let Some(t) = written {
            facts["text"] = json!(t);
        }
        done(text(&facts))
    }

    fn list(&self, folder: &Path, depth: usize, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for e in entries.flatten() {
            if files.len() > LISTED {
                return;
            }
            // Links are left out: they may lead elsewhere.
            let Ok(kind) = e.file_type() else { continue };
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() && depth < 8 {
                self.list(&e.path(), depth + 1, files);
            } else if kind.is_file() {
                files.push(self.short(&e.path()));
            }
        }
    }

    fn allowed(&self) -> &[PathBuf] {
        std::slice::from_ref(&self.root)
    }

    fn made(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.made.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The path as the assistant writes it.
    fn short(&self, path: &Path) -> String {
        let short = path.strip_prefix(&self.root).unwrap_or(path);
        short.to_string_lossy().replace('\\', "/")
    }

    /// The parts of a path below the working folder.
    fn parts(&self, name: &str) -> Result<Vec<String>, Failure> {
        let outside = || {
            let what = format!("{name} is outside the working folder");
            let fix = "Use a path inside it, such as scenes/title.scene";
            fail(SCENE_ERROR, what, fix)
        };
        let path = Path::new(name);
        let path = if path.has_root() || path.is_absolute() {
            // Windows writes a full path without links in a longer form.
            let root = self.root.to_string_lossy();
            let plain = PathBuf::from(root.strip_prefix(r"\\?\").unwrap_or(&root));
            let below = path.strip_prefix(&self.root);
            let below = below.or_else(|_| path.strip_prefix(&plain));
            below.map_err(|_| outside())?
        } else {
            path
        };
        let mut parts = vec![];
        for c in path.components() {
            match c {
                Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
                Component::CurDir => {}
                _ => return Err(outside()),
            }
        }
        if parts.is_empty() {
            let fix = "Give the name of a file in the working folder";
            return Err(fail(SCENE_ERROR, "the name of the file is empty", fix));
        }
        Ok(parts)
    }

    /// An existing file inside the working folder.
    fn find(&self, name: &str) -> Result<PathBuf, Failure> {
        let path = self
            .parts(name)?
            .iter()
            .fold(self.root.clone(), |p, n| p.join(n));
        let full = path.canonicalize().ok().filter(|p| p.is_file());
        let full = full.ok_or_else(|| {
            fail(
                MISSING_FILE,
                format!("the file {name} was not found"),
                "Check its spelling. inspect without a file lists all files",
            )
        })?;
        if !full.starts_with(&self.root) {
            let what = format!("{name} is a link to a place outside the working folder");
            return Err(fail(SCENE_ERROR, what, "Copy the file into the folder"));
        }
        Ok(full)
    }

    /// Where a new file goes. Makes the folders that are missing.
    fn place(&self, name: &str) -> Result<PathBuf, Failure> {
        let mut parts = self.parts(name)?;
        if let Some(bad) = parts.iter().find(|p| safe(p) != **p) {
            return Err(fail(
                SCENE_ERROR,
                format!("{bad} cannot be the name of a file"),
                "Use letters, numbers, spaces, - and _",
            ));
        }
        let last = parts.pop().unwrap_or_default();
        let mut folder = self.root.clone();
        for p in parts {
            let next = folder.join(p);
            if !next.exists() {
                std::fs::create_dir(&next).map_err(|e| disk(&next, e))?;
            }
            folder = next.canonicalize().map_err(|e| disk(&next, e))?;
            if !folder.starts_with(&self.root) || !folder.is_dir() {
                let what = format!("{name} is outside the working folder");
                return Err(fail(SCENE_ERROR, what, "Use another folder"));
            }
        }
        Ok(folder.join(last))
    }

    /// Where a render goes. Files that somebody else made are never replaced.
    fn output(&self, name: &str) -> Result<PathBuf, Failure> {
        let out = self.place(name)?;
        let taken = match std::fs::symlink_metadata(&out) {
            Err(_) => false,
            Ok(m) if m.is_dir() => std::fs::read_dir(&out).map_or(true, |mut d| d.next().is_some()),
            Ok(_) => true,
        };
        if taken && !self.made().contains(&out) {
            return Err(fail(
                SCENE_ERROR,
                format!("{name} exists already, and this server did not make it"),
                "Choose another name",
            ));
        }
        Ok(out)
    }

    /// Saves a scene. A scene that somebody else wrote is kept next to it, in the second file.
    fn write(&self, name: &str, text: &str) -> Result<(PathBuf, Option<PathBuf>), Failure> {
        let mut before = None;
        let file = self.place(name)?;
        if !is_scene(&file) {
            let what = format!("{name} is not the name of a scene");
            let fix = "With text, the file must end in .scene";
            return Err(fail(SCENE_ERROR, what, fix));
        }
        if !self.made().contains(&file)
            && let Ok(old) = std::fs::read(&file)
            && old != text.as_bytes()
        {
            for n in 0.. {
                let number = if n == 0 {
                    String::new()
                } else {
                    format!("-{n}")
                };
                let kept = file.with_extension(format!("before{number}.scene"));
                if !kept.exists() {
                    render::save(&kept, |p| std::fs::write(p, &old).map_err(|e| disk(p, e)))?;
                    before = Some(kept);
                    break;
                }
            }
        }
        render::save(&file, |p| std::fs::write(p, text).map_err(|e| disk(p, e)))?;
        self.made().insert(file.clone());
        Ok((file, before))
    }
}

fn is_scene(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("scene"))
}

/// A PNG that is as small as it can be.
fn compact([w, h]: [u32; 2], pixels: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_compression(png::Compression::High);
    let rgb: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[r, g, b, _]| [*r, *g, *b])
        .collect();
    let done = e.write_header().and_then(|mut e| {
        e.write_image_data(&rgb)?;
        e.finish()
    });
    done.map_err(|e| Failure {
        code: 1,
        errors: vec![Error::new(
            0,
            format!("the preview could not be made: {e}"),
            "Please report it as a bug",
        )],
    })?;
    Ok(out)
}

pub(crate) fn base64(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for three in data.chunks(3) {
        let mut bytes = [0; 3];
        bytes[..three.len()].copy_from_slice(three);
        let [a, b, c] = bytes.map(u32::from);
        let bits = a << 16 | b << 8 | c;
        for i in 0..4 {
            out.push(if i > three.len() {
                '='
            } else {
                char::from(SIGNS[(bits >> (18 - 6 * i) & 63) as usize])
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_is_as_everywhere() {
        for (from, to) in [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man", "TWFu"),
            ("Many", "TWFueQ=="),
        ] {
            assert_eq!(super::base64(from.as_bytes()), to);
        }
    }
}
