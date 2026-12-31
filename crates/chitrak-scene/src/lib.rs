//! Reads the scene language described in docs/language.md and docs/language-3d.md.
#![forbid(unsafe_code)]

mod fields;
mod json;
mod lex;
mod moment;
mod props;
mod read;
mod value;

use std::collections::BTreeMap;

pub use fields::{Field, fields, fill};
pub use moment::{Moment, ease};
pub use props::{Kind, Prop, property_names};
pub use value::{Color, Ease, Key, Length, Paint, Stop, Time, Value};

pub const MAX_SIDE: f64 = 16_384.0;
pub const MAX_SECONDS: i64 = 600;
/// Groups inside groups. With the scene itself and a property this makes the 64 levels of the brief.
pub const MAX_DEPTH: usize = 62;

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub size: [u32; 2],
    /// Frames per second as an exact fraction, such as 30000/1001.
    pub fps: [u32; 2],
    pub length: Time,
    pub background: Color,
    pub objects: Vec<Object>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub kind: Kind,
    /// The words of a text, the data of a path, the file of an image, a model or a sky, or `studio`.
    pub content: String,
    pub name: Option<String>,
    pub mask: bool,
    pub set: BTreeMap<Prop, Value>,
    pub animate: BTreeMap<Prop, Vec<Key>>,
    pub objects: Vec<Object>,
    /// 0 when the scene came from JSON.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Error {
    /// 0 when the mistake is not on one line.
    pub line: usize,
    pub message: String,
    pub fix: String,
}

impl Error {
    pub fn new(line: usize, message: impl Into<String>, fix: impl Into<String>) -> Self {
        Error {
            line,
            message: message.into(),
            fix: fix.into(),
        }
    }
}

impl Scene {
    /// Reads scene text. `set` replaces the values of `let` lines.
    pub fn parse(text: &str, set: &[(String, String)]) -> Result<Scene, Vec<Error>> {
        read::read(text, set)
    }

    /// Reads the JSON form, with the same checks as the text form.
    pub fn from_json(json: &str) -> Result<Scene, Vec<Error>> {
        json::read(json)
    }

    /// The JSON form. Values of `let` lines are already filled in.
    pub fn to_json(&self) -> String {
        json::write(self)
    }
}
