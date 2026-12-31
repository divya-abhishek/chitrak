//! The starter projects that are built into the program.
use std::path::Path;

use crate::check::{Failure, MISSING_FILE, SCENE_ERROR};
use crate::render::{disk, fail};

pub struct Template {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// How it looks, as a PNG 480 pixels wide.
    pub picture: &'static [u8],
    files: &'static [(&'static str, &'static [u8])],
}

/// The scene in every project.
pub const SCENE: &str = "project.scene";

// One copy of each, however many templates use it.
static INTER: &[u8] = include_bytes!("../templates/shared/Inter.ttf");
static INTER_LICENCE: &[u8] = include_bytes!("../templates/shared/Inter-licence.txt");
static LOGO: &[u8] = include_bytes!("../templates/shared/logo.svg");
static PHOTO_1: &[u8] = include_bytes!("../templates/shared/photo-1.jpg");
static PHOTO_2: &[u8] = include_bytes!("../templates/shared/photo-2.jpg");
static PHOTO_3: &[u8] = include_bytes!("../templates/shared/photo-3.jpg");
static TOY_CAR: &[u8] = include_bytes!("../templates/shared/toy-car.glb");

macro_rules! template {
    ($name:literal, $title:literal, $about:literal, [$($file:literal = $data:ident),*]) => {
        Template {
            name: $name,
            title: $title,
            about: $about,
            picture: include_bytes!(concat!("../templates/", $name, "/picture.png")),
            files: &[
                (SCENE, include_bytes!(concat!("../templates/", $name, "/project.scene"))),
                ("Inter.ttf", INTER),
                ("Inter-licence.txt", INTER_LICENCE),
                $(($file, $data)),*
            ],
        }
    };
}

pub static ALL: [Template; 6] = [
    template!(
        "title-card",
        "Title card",
        "A large headline to open a video",
        []
    ),
    template!(
        "name-tag",
        "Name tag",
        "A name and a job to lay over another video. Makes see-through pictures",
        []
    ),
    template!(
        "logo-reveal",
        "Logo reveal",
        "Your logo appears, with a line below it",
        ["logo.svg" = LOGO]
    ),
    template!(
        "photo-story",
        "Photo story",
        "Three photos with a caption each",
        [
            "photo-1.jpg" = PHOTO_1,
            "photo-2.jpg" = PHOTO_2,
            "photo-3.jpg" = PHOTO_3
        ]
    ),
    template!(
        "product-spin",
        "Product spin",
        "Your 3D model turns once, with its name and price",
        ["toy-car.glb" = TOY_CAR]
    ),
    template!(
        "phone-offer",
        "Phone offer",
        "An upright video with a photo and an offer, for phones",
        ["photo-2.jpg" = PHOTO_2]
    ),
];

pub fn find(name: &str) -> Result<&'static Template, Failure> {
    ALL.iter().find(|t| t.name == name).ok_or_else(|| {
        let names: Vec<_> = ALL.iter().map(|t| t.name).collect();
        let fix = format!("Use one of: {}", names.join(", "));
        fail(SCENE_ERROR, format!("there is no template {name}"), fix)
    })
}

impl Template {
    /// Copies the project into a new folder.
    pub fn copy(&self, folder: &Path) -> Result<(), Failure> {
        let shown = folder.display();
        if folder.exists() {
            let fix = "Choose the name of a new folder";
            return Err(fail(SCENE_ERROR, format!("{shown} already exists"), fix));
        }
        let parent = folder.parent().filter(|p| !p.as_os_str().is_empty());
        if parent.is_some_and(|p| !p.is_dir()) {
            let message = format!("there is no folder to put {shown} in");
            let fix = "Create it first, or check its spelling";
            return Err(fail(MISSING_FILE, message, fix));
        }
        std::fs::create_dir(folder).map_err(|e| disk(folder, e))?;
        // Windows leaves out a space at the end of the name.
        let folder = &folder.canonicalize().map_err(|e| disk(folder, e))?;
        for (name, data) in self.files {
            let file = folder.join(name);
            std::fs::write(&file, data).map_err(|e| disk(&file, e))?;
        }
        Ok(())
    }
}
