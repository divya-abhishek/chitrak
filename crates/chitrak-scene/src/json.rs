//! The JSON form. Values are written exactly as in the scene language and read
//! by the same code, so both forms always follow the same rules.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::read::{Cursor, Settings, blank, check_content, finish, property, whole};
use crate::{Error, Kind, MAX_DEPTH, Object, Scene, Value};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonScene {
    version: u32,
    size: String,
    fps: String,
    length: String,
    background: String,
    objects: Vec<JsonObject>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonObject {
    kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mask: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    set: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    animate: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objects: Vec<JsonObject>,
}

pub fn write(scene: &Scene) -> String {
    fn object(o: &Object) -> JsonObject {
        JsonObject {
            kind: o.kind.name().into(),
            content: o.content.clone(),
            name: o.name.clone(),
            mask: o.mask,
            set: o
                .set
                .iter()
                .map(|(p, v)| {
                    (
                        p.name().into(),
                        if let Value::File(f) = v {
                            f.clone()
                        } else {
                            v.to_string()
                        },
                    )
                })
                .collect(),
            animate: o
                .animate
                .iter()
                .map(|(p, k)| {
                    (
                        p.name().into(),
                        k.iter()
                            .map(|k| k.to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                    )
                })
                .collect(),
            objects: o.objects.iter().map(object).collect(),
        }
    }
    let json = JsonScene {
        version: 0,
        size: format!("{}x{}", scene.size[0], scene.size[1]),
        fps: if scene.fps[1] == 1 {
            scene.fps[0].to_string()
        } else {
            format!("{}/{}", scene.fps[0], scene.fps[1])
        },
        length: scene.length.to_string(),
        background: if scene.background.0[3] == 0 {
            "transparent".into()
        } else {
            scene.background.to_string()
        },
        objects: scene.objects.iter().map(object).collect(),
    };
    serde_json::to_string_pretty(&json).expect("plain strings and lists always become JSON")
}

pub fn read(json: &str) -> Result<Scene, Vec<Error>> {
    let scene: JsonScene = serde_json::from_str(json).map_err(|e| {
        vec![Error::new(
            e.line(),
            format!("this is not a scene in JSON form: {e}"),
            "Compare it with docs/scene.schema.json",
        )]
    })?;
    if scene.version != 0 {
        return Err(vec![Error::new(
            0,
            format!("this scene uses version {} of the language", scene.version),
            "This program reads version 0",
        )]);
    }
    let (mut errors, mut settings, lets) = (vec![], Settings::default(), BTreeMap::new());
    for (name, value) in [
        ("size", &scene.size),
        ("fps", &scene.fps),
        ("length", &scene.length),
        ("background", &scene.background),
    ] {
        let read = Cursor::new(value, &lets)
            .and_then(|mut c| settings.read(name, &mut c).and_then(|()| end(&c)));
        read.unwrap_or_else(|p| errors.push(place(name, p)));
    }
    let objects = list(scene.objects, "objects", 0, false, &mut errors);
    if errors.is_empty() {
        errors = whole(&objects);
    }
    let scene = settings.scene(objects);
    if errors.is_empty() {
        scene
    } else {
        Err(errors)
    }
}

fn place(place: &str, (message, fix): (String, String)) -> Error {
    Error::new(0, format!("{place}: {message}"), fix)
}

fn end(c: &Cursor) -> Result<(), (String, String)> {
    if c.done() {
        Ok(())
    } else {
        Err((
            "there is more than one value".into(),
            "Keep one value".into(),
        ))
    }
}

fn list(
    objects: Vec<JsonObject>,
    path: &str,
    depth: usize,
    inside: bool,
    errors: &mut Vec<Error>,
) -> Vec<Object> {
    objects
        .into_iter()
        .enumerate()
        .map(|(i, o)| object(o, &format!("{path}[{i}]"), depth, inside, errors))
        .collect()
}

fn object(
    json: JsonObject,
    path: &str,
    depth: usize,
    inside: bool,
    errors: &mut Vec<Error>,
) -> Object {
    let Some(kind) = Kind::find(&json.kind, inside) else {
        let names: Vec<_> = if inside {
            Kind::SPACE.iter().map(|(n, _)| *n).collect()
        } else {
            Kind::FLAT.iter().map(|(n, _)| *n).collect()
        };
        let place_of = if inside { "inside" } else { "outside" };
        errors.push(place(
            path,
            (
                format!("there is no {} {place_of} a world", json.kind),
                format!("Use one of: {}", names.join(", ")),
            ),
        ));
        return blank(Kind::Group, 0);
    };
    let (lets, before) = (BTreeMap::new(), errors.len());
    let mut o = Object {
        name: json.name,
        mask: json.mask,
        content: json.content,
        ..blank(kind, 0)
    };
    let mut fail =
        |message: &str, fix: &str| errors.push(place(path, (message.into(), fix.into())));
    if kind.has_content() == o.content.trim().is_empty() {
        fail(
            "content is for the words of a text, the data of a path, or a file",
            "Add content, or remove it from other objects",
        );
    } else if let Err((message, fix)) = check_content(kind, &o.content) {
        fail(&message, &fix);
    }
    if kind == Kind::World && (depth > 0 || o.mask) {
        fail(
            "a world cannot be inside a group or be a mask",
            "Move it to the first list of objects",
        );
    }
    if o.mask && inside {
        fail("a mask works only in 2D", "Remove it");
    }
    if !json.objects.is_empty() && !kind.holds_objects() {
        fail("only a group can hold other objects", "Put them in a group");
    }
    if o.mask && depth == 0 {
        fail(
            "a mask must be inside a group",
            "Put it in a group with the objects it should cut",
        );
    }
    if depth >= MAX_DEPTH {
        fail(
            "the groups are nested too deeply",
            "Use fewer groups inside each other",
        );
    }
    for (name, text) in &json.set {
        let read = property(name, kind).and_then(|p| {
            // A font is a plain file name here, without the extra quotes.
            let value = if name == "font" {
                Value::File(text.clone())
            } else {
                let mut c = Cursor::new(text, &lets)?;
                let value = c.value(p, kind)?;
                end(&c)?;
                value
            };
            o.set.insert(p, value);
            Ok(())
        });
        read.unwrap_or_else(|p| errors.push(place(&format!("{path}.set.{name}"), p)));
    }
    for (name, text) in &json.animate {
        let read = property(name, kind).and_then(|p| {
            Ok(_ = o
                .animate
                .insert(p, Cursor::new(text, &lets)?.keys(p, kind)?))
        });
        read.unwrap_or_else(|p| errors.push(place(&format!("{path}.animate.{name}"), p)));
    }
    let inside = inside || kind == Kind::World;
    let below = format!("{path}.objects");
    o.objects = list(json.objects, &below, depth + 1, inside, errors);
    if errors.len() == before
        && let Err(p) = finish(&mut o, None)
    {
        errors.push(place(path, p));
    }
    o
}
