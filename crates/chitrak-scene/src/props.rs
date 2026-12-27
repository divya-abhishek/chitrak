//! One table with every kind of object and every property. The reader, the
//! error messages and the JSON schema all follow it.
use Kind::{Box, Circle, Group, Image, Path, Text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Box,
    Circle,
    Path,
    Image,
    Group,
}

impl Kind {
    pub const NAMES: [(&'static str, Kind); 6] = [
        ("text", Text),
        ("box", Box),
        ("circle", Circle),
        ("path", Path),
        ("image", Image),
        ("group", Group),
    ];

    pub fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(_, k)| *k == self)
            .map_or("", |(n, _)| n)
    }
}

/// How a value is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Form {
    /// Smallest and largest value, and whether `deg` may follow.
    Number(f64, f64, bool),
    Length(f64),
    Pair,
    /// `480x80` for boxes and images, one number for text and circles.
    Size,
    Paint,
    Word(&'static [&'static str]),
    File,
    Time,
    Stroke,
    Shadow,
}

pub(crate) struct Spec {
    pub prop: Prop,
    pub name: &'static str,
    pub form: Form,
    pub animated: bool,
    pub kinds: &'static [Kind],
    pub example: &'static str,
}

const ALL: &[Kind] = &[Text, Box, Circle, Path, Image, Group];
const PAINTED: &[Kind] = &[Text, Box, Circle, Path];
const ANCHORS: &[&str] = &[
    "top-left",
    "top",
    "top-right",
    "left",
    "center",
    "right",
    "bottom-left",
    "bottom",
    "bottom-right",
];
const BIG: f64 = 1e6;

macro_rules! props {
    ($($prop:ident $name:literal $form:expr, $animated:literal, $kinds:expr, $example:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Prop { $($prop),* }
        pub(crate) const SPECS: &[Spec] = &[$(Spec { prop: Prop::$prop, name: $name, form: $form, animated: $animated, kinds: $kinds, example: $example }),*];
    };
}

props! {
    At "at" Form::Pair, true, ALL, "at 960,540";
    X "x" Form::Length(-BIG), true, ALL, "x 960";
    Y "y" Form::Length(-BIG), true, ALL, "y 540";
    Anchor "anchor" Form::Word(ANCHORS), false, &[Text, Box, Circle, Image], "anchor left";
    Pivot "pivot" Form::Pair, true, ALL, "pivot 960,540";
    Scale "scale" Form::Number(-1000.0, 1000.0, false), true, ALL, "scale 1.5";
    Rotate "rotate" Form::Number(-BIG, BIG, true), true, ALL, "rotate 45deg";
    Opacity "opacity" Form::Number(0.0, 1.0, false), true, ALL, "opacity 0.5";
    Blur "blur" Form::Number(0.0, 1000.0, false), true, ALL, "blur 16";
    Start "start" Form::Time, false, ALL, "start 2s";
    End "end" Form::Time, false, ALL, "end 5s";
    Size "size" Form::Size, true, &[Text, Box, Circle, Image], "size 480x80";
    Width "width" Form::Length(0.0), true, &[Box, Image], "width 480";
    Height "height" Form::Length(0.0), true, &[Box, Image], "height 80";
    Radius "radius" Form::Number(0.0, BIG, false), true, &[Box, Image], "radius 12";
    Fit "fit" Form::Word(&["cover", "contain", "stretch"]), false, &[Image], "fit cover";
    Font "font" Form::File, false, &[Text], "font \"fonts/Inter.ttf\"";
    Weight "weight" Form::Number(1.0, 1000.0, false), true, &[Text], "weight 700";
    Wrap "wrap" Form::Length(0.0), true, &[Text], "wrap 800";
    Align "align" Form::Word(&["left", "center", "right"]), false, &[Text], "align center";
    Line "line" Form::Number(0.0, 100.0, false), true, &[Text], "line 1.2";
    Spacing "spacing" Form::Number(-1000.0, 1000.0, false), true, &[Text], "spacing 2";
    Fill "fill" Form::Paint, true, PAINTED, "fill #FF5A00";
    Stroke "stroke" Form::Stroke, false, PAINTED, "stroke #101418 8";
    Dash "dash" Form::Pair, false, PAINTED, "dash 24,14";
    Cap "cap" Form::Word(&["butt", "round", "square"]), false, PAINTED, "cap round";
    Join "join" Form::Word(&["miter", "round", "bevel"]), false, PAINTED, "join round";
    Shadow "shadow" Form::Shadow, false, PAINTED, "shadow 0,24 48 #00000073";
}

impl Prop {
    pub(crate) fn spec(self) -> &'static Spec {
        &SPECS[self as usize]
    }
}

/// Every property, or only those that can be animated, in the order of the reference.
pub fn property_names(animated: bool) -> Vec<&'static str> {
    SPECS
        .iter()
        .filter(|s| s.animated || !animated)
        .map(|s| s.name)
        .collect()
}

/// Words that cannot be names. The 3D words are kept free for the next version.
pub(crate) const RESERVED: &[&str] = &[
    "fps",
    "length",
    "background",
    "let",
    "mask",
    "ease",
    "linear",
    "radial",
    "to",
    "in",
    "out",
    "in-out",
    "step",
    "transparent",
    "camera",
    "sky",
    "light",
    "model",
    "sphere",
    "plane",
    "ground",
    "sun",
    "point",
    "spot",
    "area",
    "look",
    "lens",
    "world",
    "audio",
];

/// Words people bring from other tools.
const OTHER_WORDS: &[(&str, &str)] = &[
    ("color", "fill"),
    ("colour", "fill"),
    ("position", "at"),
    ("pos", "at"),
    ("font-size", "size"),
    ("font-weight", "weight"),
    ("font-family", "font"),
    ("rotation", "rotate"),
    ("alpha", "opacity"),
    ("border", "stroke"),
    ("rect", "box"),
    ("rectangle", "box"),
    ("ellipse", "circle"),
    ("svg", "image"),
    ("img", "image"),
    ("picture", "image"),
    ("origin", "pivot"),
    ("duration", "length"),
    ("letter-spacing", "spacing"),
    ("line-height", "line"),
];

/// The closest of `words` to a misspelled one.
pub(crate) fn closest<'a>(word: &str, words: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let words: Vec<&str> = words.into_iter().collect();
    let lower = word.to_lowercase();
    if let Some(known) = OTHER_WORDS
        .iter()
        .find(|(o, _)| *o == lower)
        .and_then(|(_, w)| words.iter().find(|x| *x == w))
    {
        return Some(known);
    }
    // Long words cannot be near misses, and comparing them would be slow.
    if lower.len() > 40 {
        return None;
    }
    let limit = if lower.chars().count() < 3 { 1 } else { 2 };
    words
        .into_iter()
        .map(|w| (distance(&lower, w), w))
        .filter(|(d, w)| *d <= limit && *d < w.len())
        .min_by_key(|(d, _)| *d)
        .map(|(_, w)| w)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != *y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            corner = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}
