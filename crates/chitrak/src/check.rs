//! Loads a scene and checks everything that can be known without drawing it.
use std::cell::RefCell;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use chitrak_draw::Artist;
use chitrak_scene::{Error, Kind, Object, Prop, Scene, Value};
use chitrak_world::Stage;
use vello_cpu::kurbo::BezPath;

const MAX_FILE: u64 = 32 << 20;
const MAX_ASSET: u64 = 1 << 30;

/// Exit codes from the brief.
pub const SCENE_ERROR: u8 = 2;
pub const MISSING_FILE: u8 = 3;

#[derive(Debug)]
pub struct Failure {
    pub code: u8,
    pub errors: Vec<Error>,
}

/// The folders a scene may read from. Links are resolved before the check.
pub struct Folders {
    scene: PathBuf,
    allowed: Vec<PathBuf>,
}

impl Folders {
    pub fn find(&self, name: &str) -> Result<PathBuf, (u8, String, String)> {
        let path = Path::new(name);
        if path
            .components()
            .any(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
        {
            return Err((SCENE_ERROR, format!("{name} is a full path"), "Put the file next to the scene, and write its path from there, such as images/photo.jpg".into()));
        }
        let full = self.scene.join(path).canonicalize().map_err(|_| {
            (
                MISSING_FILE,
                format!("the file {name} was not found"),
                "Check its spelling. The path starts at the scene's folder".to_string(),
            )
        })?;
        if !self.allowed.iter().any(|dir| full.starts_with(dir)) {
            return Err((
                SCENE_ERROR,
                format!("{name} is outside the scene's folder"),
                "Copy it next to the scene, or allow its folder with --allow-dir FOLDER".into(),
            ));
        }
        if !full.is_file() {
            return Err((
                MISSING_FILE,
                format!("{name} is not a file"),
                "Name one file, not a folder".into(),
            ));
        }
        Ok(full)
    }
}

pub fn load(
    file: &Path,
    set: &[(String, String)],
    allow: &[PathBuf],
) -> Result<(Scene, Folders), Failure> {
    let fail = |code, message: String, fix: &str| Failure {
        code,
        errors: vec![Error::new(0, message, fix)],
    };
    let shown = file.display();
    let path = file.canonicalize().map_err(|_| {
        fail(
            MISSING_FILE,
            format!("the file {shown} was not found"),
            "Check its spelling and folder",
        )
    })?;
    let scene = if is_model(&path) {
        if !set.is_empty() {
            return Err(fail(
                SCENE_ERROR,
                "--set changes a value in a scene, and there is no scene".into(),
                "Leave --set out, or put the model in a scene",
            ));
        }
        turntable(&path)?
    } else {
        read(&path, file, set)?
    };

    let home = path.parent().unwrap_or(&path).to_path_buf();
    let mut allowed = vec![home.clone()];
    for dir in allow {
        allowed.push(dir.canonicalize().map_err(|_| {
            fail(
                MISSING_FILE,
                format!("the folder {} was not found", dir.display()),
                "Check the folder after --allow-dir",
            )
        })?);
    }
    let folders = Folders {
        scene: home,
        allowed,
    };
    let (mut code, mut errors) = (0, vec![]);
    objects(&scene.objects, &folders, &mut |line, c, message, fix| {
        // A mistake in the scene is reported before a missing file.
        code = if code == SCENE_ERROR { code } else { c };
        errors.push(Error { line, message, fix });
    });
    if errors.is_empty() {
        Ok((scene, folders))
    } else {
        Err(Failure { code, errors })
    }
}

/// Reads a scene, or puts one around a drawing.
fn read(path: &Path, file: &Path, set: &[(String, String)]) -> Result<Scene, Failure> {
    let shown = file.display();
    let fail = |code, message: String, fix: &str| Failure {
        code,
        errors: vec![Error::new(0, message, fix)],
    };
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|e| {
            fail(
                MISSING_FILE,
                format!("{shown} cannot be opened: {e}"),
                "Check that it is a file you may read",
            )
        })?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(fail(
            SCENE_ERROR,
            format!("{shown} is larger than 32 MB"),
            "Split the scene into smaller ones",
        ));
    }
    let svg = is_svg(path).then(|| around(path, &bytes)).transpose()?;
    let text = String::from_utf8(bytes).map_err(|_| {
        fail(
            SCENE_ERROR,
            format!("{shown} is not a text file in UTF-8"),
            "Save it as UTF-8 in your text editor",
        )
    })?;
    let scene = match svg {
        Some(scene) => Ok(scene),
        None if is_json(path) && !set.is_empty() => {
            return Err(no_values());
        }
        None if is_json(path) => Scene::from_json(&text),
        None => Scene::parse(&text, set),
    };
    scene.map_err(|errors| Failure {
        code: SCENE_ERROR,
        errors,
    })
}

fn ends(path: &Path, with: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(with))
}

/// Whether the file is a scene in its JSON form.
pub(crate) fn is_json(file: &Path) -> bool {
    ends(file, "json")
}

pub(crate) fn no_values() -> Failure {
    crate::render::fail(
        SCENE_ERROR,
        "a scene in JSON has no let lines, so its values cannot be set",
        "Change the JSON itself, or use a .scene file with let lines",
    )
}

/// Whether the file is a 3D model that is rendered without a scene.
pub fn is_model(file: &Path) -> bool {
    ends(file, "glb") || ends(file, "gltf")
}

/// One slow turn of a model in a studio.
fn turntable(path: &Path) -> Result<Scene, Failure> {
    let mut scene =
        Scene::parse(include_str!("turntable.scene"), &[]).map_err(|errors| Failure {
            code: SCENE_ERROR,
            errors,
        })?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    for o in scene.objects.iter_mut().flat_map(|w| &mut w.objects) {
        o.line = 0;
        if o.kind == Kind::Model {
            o.content = name.to_string();
        }
    }
    Ok(scene)
}

/// Whether the file is a drawing that is rendered without a scene.
pub fn is_svg(file: &Path) -> bool {
    ends(file, "svg")
}

/// A transparent scene of one frame with nothing but this SVG file in it.
fn around(path: &Path, data: &[u8]) -> Result<Scene, Failure> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let fail = |message: String, fix: String| Failure {
        code: SCENE_ERROR,
        errors: vec![Error::new(0, message, fix)],
    };
    let size =
        chitrak_draw::svg_size(data).map_err(|(what, fix)| fail(format!("{name} {what}"), fix))?;
    let [w, h] = size.map(|s| s.round().max(1.0));
    if w.max(h) > chitrak_scene::MAX_SIDE {
        return Err(fail(
            format!("{name} is {w}x{h}, which is too large"),
            format!(
                "Give it a width and height of at most {}",
                chitrak_scene::MAX_SIDE
            ),
        ));
    }
    let text = format!(
        "size {w}x{h} fps 1 length 1s\nbackground transparent\nimage \"it.svg\" size {w}x{h} fit stretch"
    );
    let mut scene = Scene::parse(&text, &[]).map_err(|errors| Failure {
        code: SCENE_ERROR,
        errors,
    })?;
    scene.objects[0].content = name.into_owned();
    scene.objects[0].line = 0;
    Ok(scene)
}

/// A scene with everything loaded, ready to draw.
pub struct Open {
    pub artist: Artist,
    /// The 3D part, if there is one.
    pub stage: Option<Stage>,
    /// Every file the scene uses.
    pub used: Vec<PathBuf>,
}

/// Loads a scene with its fonts, pictures and models.
pub fn open(
    file: &Path,
    set: &[(String, String)],
    allow: &[PathBuf],
    size: Option<[u32; 2]>,
) -> Result<Open, Failure> {
    let (mut scene, folders) = load(file, set, allow)?;
    // Without a scene the picture may have any shape.
    if is_model(file) {
        scene.size = size.unwrap_or(scene.size);
    }
    let used = RefCell::new(vec![file.canonicalize().unwrap_or_default()]);
    let read = |name: &str| {
        let path = folders.find(name).map_err(|(_, message, _)| message)?;
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > MAX_ASSET {
            return Err("it is larger than 1 GB".into());
        }
        used.borrow_mut().push(path.clone());
        std::fs::read(path).map_err(|e| e.to_string())
    };
    let loaded = crate::render::guarded(|| {
        let stage = Stage::load(&scene, &read);
        Ok((Artist::new(scene, &read), stage))
    })?;
    match loaded {
        (Ok(artist), Ok(stage)) => Ok(Open {
            artist,
            stage,
            used: used.into_inner(),
        }),
        (artist, stage) => {
            let mut errors = artist.err().unwrap_or_default();
            errors.extend(stage.err().unwrap_or_default());
            errors.sort_by_key(|e| e.line);
            Err(Failure {
                code: SCENE_ERROR,
                errors,
            })
        }
    }
}

fn objects(list: &[Object], folders: &Folders, report: &mut impl FnMut(usize, u8, String, String)) {
    for o in list {
        let font = match o.set.get(&Prop::Font) {
            Some(Value::File(f)) => Some(f),
            _ => None,
        };
        let file = match o.kind {
            Kind::Image | Kind::Image3 | Kind::Model => true,
            Kind::Sky => o.content != "studio",
            _ => false,
        };
        let image = file.then_some(&o.content);
        for name in font.into_iter().chain(image) {
            if let Err((code, message, fix)) = folders.find(name) {
                report(o.line, code, message, fix);
            }
        }
        if o.kind == Kind::Path
            && let Err(e) = BezPath::from_svg(&o.content)
        {
            report(
                o.line,
                SCENE_ERROR,
                format!("this path data cannot be read: {e}"),
                "Use SVG path data, such as M0 0L100 50".into(),
            );
        }
        objects(&o.objects, folders, report);
    }
}
