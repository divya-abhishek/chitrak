//! One table with every kind of object and every property. The reader, the
//! error messages and the JSON schema all follow it.
use Kind::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Box,
    Circle,
    Path,
    Image,
    Group,
    /// Holds everything 3D. The kinds after it exist only inside it.
    World,
    Camera,
    Sky,
    Sun,
    Area,
    Point,
    Spot,
    Model,
    Box3,
    Sphere,
    Ground,
    Text3,
    Image3,
    Group3,
}

impl Kind {
    pub const FLAT: [(&'static str, Kind); 7] = [
        ("text", Text),
        ("box", Box),
        ("circle", Circle),
        ("path", Path),
        ("image", Image),
        ("group", Group),
        ("world", World),
    ];
    /// Inside a world, some words of 2D mean something else.
    pub const SPACE: [(&'static str, Kind); 13] = [
        ("camera", Camera),
        ("sky", Sky),
        ("light sun", Sun),
        ("light area", Area),
        ("light point", Point),
        ("light spot", Spot),
        ("model", Model),
        ("box", Box3),
        ("sphere", Sphere),
        ("ground", Ground),
        ("text", Text3),
        ("image", Image3),
        ("group", Group3),
    ];

    /// The kind with this name, inside or outside a world.
    pub(crate) fn find(name: &str, inside: bool) -> Option<Kind> {
        let names: &[_] = if inside { &Self::SPACE } else { &Self::FLAT };
        names.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
    }

    /// The words that can start an object, inside or outside a world.
    pub(crate) fn words(inside: bool) -> Vec<&'static str> {
        let names: &[_] = if inside { &Self::SPACE } else { &Self::FLAT };
        let mut words: Vec<_> = names
            .iter()
            .map(|(n, _)| n.split(' ').next().unwrap_or(n))
            .collect();
        words.dedup();
        words
    }

    pub fn is_3d(self) -> bool {
        Self::SPACE.iter().any(|(_, k)| *k == self)
    }

    pub fn holds_objects(self) -> bool {
        matches!(self, Group | Group3 | World)
    }

    pub fn is_text(self) -> bool {
        matches!(self, Text | Text3)
    }

    /// Whether something in quotes, or a word such as studio, follows the kind.
    pub(crate) fn has_content(self) -> bool {
        matches!(self, Text | Path | Image | Text3 | Image3 | Model | Sky)
    }

    pub fn name(self) -> &'static str {
        Self::FLAT
            .iter()
            .chain(&Self::SPACE)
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
    /// `x,y,z` in metres.
    Place,
    /// A place or the name of an object, and for `true` also a distance.
    Target(bool),
    /// `1x0.5x1`, or one number for all three sides.
    Solid,
    /// `2x1`, or one number for both sides.
    Flat,
    /// One plain colour.
    Color,
    /// 0 or 1.
    Switch,
    /// The name of an animation in quotes, or `none`.
    Clip,
}

pub(crate) struct Spec {
    pub prop: Prop,
    pub form: Form,
    pub animated: bool,
    pub kinds: &'static [Kind],
    pub example: &'static str,
}

const ALL: &[Kind] = &[Text, Box, Circle, Path, Image, Group];
const PAINTED_3D: &[Kind] = &[Box3, Sphere, Ground, Sun, Area, Point, Spot];
const MOVED: &[Kind] = &[Model, Box3, Sphere, Ground, Text3, Image3, Group3];
const PLACED: &[Kind] = &[
    Camera, Area, Point, Spot, Model, Box3, Sphere, Ground, Text3, Image3, Group3,
];
const TIMED: &[Kind] = &[
    World, Sun, Area, Point, Spot, Model, Box3, Sphere, Ground, Text3, Image3, Group3,
];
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
/// The farthest place in metres that still leaves 32-bit numbers about a centimetre of accuracy.
const FAR: f64 = 1e5;

macro_rules! props {
    ($($prop:ident $name:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Prop { $($prop),* }
        const NAMES: &[(&str, Prop)] = &[$(($name, Prop::$prop)),*];
    };
}

macro_rules! specs {
    ($table:ident: $($prop:ident $form:expr, $animated:literal, $kinds:expr, $example:literal;)*) => {
        const $table: &[Spec] = &[$(Spec { prop: Prop::$prop, form: $form, animated: $animated, kinds: $kinds, example: $example }),*];
    };
}

props! {
    At "at";
    X "x";
    Y "y";
    Anchor "anchor";
    Pivot "pivot";
    Scale "scale";
    Rotate "rotate";
    Opacity "opacity";
    Blur "blur";
    Start "start";
    End "end";
    Size "size";
    Width "width";
    Height "height";
    Radius "radius";
    Fit "fit";
    Font "font";
    Weight "weight";
    Wrap "wrap";
    Align "align";
    Line "line";
    Spacing "spacing";
    Fill "fill";
    Stroke "stroke";
    Dash "dash";
    Cap "cap";
    Join "join";
    Shadow "shadow";
    Z "z";
    Turn "turn";
    Tilt "tilt";
    Roll "roll";
    Clip "clip";
    Depth "depth";
    Rough "rough";
    Metal "metal";
    Look "look";
    Lens "lens";
    Ortho "ortho";
    Fstop "fstop";
    Focus "focus";
    Shutter "shutter";
    Exposure "exposure";
    Tone "tone";
    Power "power";
    Show "show";
    Azimuth "azimuth";
    Elevation "elevation";
    Cone "cone";
    Soft "soft";
}

specs! { FLAT:
At Form::Pair, true, ALL, "at 960,540";
X Form::Length(-BIG), true, ALL, "x 960";
Y Form::Length(-BIG), true, ALL, "y 540";
Anchor Form::Word(ANCHORS), false, &[Text, Box, Circle, Image], "anchor left";
Pivot Form::Pair, true, ALL, "pivot 960,540";
Scale Form::Number(-1000.0, 1000.0, false), true, ALL, "scale 1.5";
Rotate Form::Number(-BIG, BIG, true), true, ALL, "rotate 45deg";
Opacity Form::Number(0.0, 1.0, false), true, ALL, "opacity 0.5";
Blur Form::Number(0.0, 1000.0, false), true, ALL, "blur 16";
Start Form::Time, false, ALL, "start 2s";
End Form::Time, false, ALL, "end 5s";
Size Form::Size, true, &[Text, Box, Circle, Image], "size 480x80";
Width Form::Length(0.0), true, &[Box, Image], "width 480";
Height Form::Length(0.0), true, &[Box, Image], "height 80";
Radius Form::Number(0.0, BIG, false), true, &[Box, Image], "radius 12";
Fit Form::Word(&["cover", "contain", "stretch"]), false, &[Image], "fit cover";
Font Form::File, false, &[Text], "font \"fonts/Inter.ttf\"";
Weight Form::Number(1.0, 1000.0, false), true, &[Text], "weight 700";
Wrap Form::Length(0.0), true, &[Text], "wrap 800";
Align Form::Word(&["left", "center", "right"]), false, &[Text], "align center";
Line Form::Number(0.0, 100.0, false), true, &[Text], "line 1.2";
Spacing Form::Number(-1000.0, 1000.0, false), true, &[Text], "spacing 2";
Fill Form::Paint, true, PAINTED, "fill #FF5A00";
Stroke Form::Stroke, false, PAINTED, "stroke #101418 8";
Dash Form::Pair, false, PAINTED, "dash 24,14";
Cap Form::Word(&["butt", "round", "square"]), false, PAINTED, "cap round";
Join Form::Word(&["miter", "round", "bevel"]), false, PAINTED, "join round";
Shadow Form::Shadow, false, PAINTED, "shadow 0,24 48 #00000073";}

// The same property can be written differently on different kinds.
specs! { SPACE:
    At Form::Place, true, PLACED, "at 0,0.75,4.2";
    X Form::Number(-FAR, FAR, false), true, PLACED, "x 1.5";
    Y Form::Number(-FAR, FAR, false), true, PLACED, "y 0.5";
    Z Form::Number(-FAR, FAR, false), true, PLACED, "z -2";
    Anchor Form::Word(&["center", "bottom"]), false, &[Model, Box3, Sphere, Text3, Image3], "anchor bottom";
    Turn Form::Number(-BIG, BIG, true), true, &[Sky, Model, Box3, Sphere, Ground, Text3, Image3, Group3], "turn 45deg";
    Tilt Form::Number(-BIG, BIG, true), true, MOVED, "tilt 10deg";
    Roll Form::Number(-BIG, BIG, true), true, MOVED, "roll 10deg";
    Scale Form::Number(0.0, FAR, false), true, MOVED, "scale 1.5";
    Fit Form::Number(0.0, FAR, false), false, &[Model], "fit 1";
    Clip Form::Clip, false, &[Model], "clip \"Run\"";
    Opacity Form::Number(0.0, 1.0, false), true, &[World, Text3], "opacity 0.5";
    Blur Form::Number(0.0, 1000.0, false), true, &[Text3], "blur 0.1";
    Start Form::Time, false, TIMED, "start 2s";
    End Form::Time, false, TIMED, "end 5s";
    Size Form::Solid, true, &[Box3, Sphere], "size 1x0.5x1";
    Size Form::Flat, true, &[Area, Ground, Image3], "size 2x1";
    Size Form::Number(0.0, FAR, false), true, &[Point, Spot, Text3], "size 0.4";
    Size Form::Number(0.0, 90.0, true), true, &[Sun], "size 0.5";
    Depth Form::Number(0.0, FAR, false), true, &[Text3], "depth 0.1";
    Font Form::File, false, &[Text3], "font \"fonts/Inter.ttf\"";
    Weight Form::Number(1.0, 1000.0, false), true, &[Text3], "weight 700";
    Wrap Form::Number(0.0, FAR, false), true, &[Text3], "wrap 3";
    Align Form::Word(&["left", "center", "right"]), false, &[Text3], "align center";
    Line Form::Number(0.0, 100.0, false), true, &[Text3], "line 1.2";
    Spacing Form::Number(-1000.0, 1000.0, false), true, &[Text3], "spacing 0.01";
    Fill Form::Paint, true, &[Text3], "fill #FF5A00";
    Fill Form::Color, true, PAINTED_3D, "fill #FF5A00";
    Stroke Form::Stroke, false, &[Text3], "stroke #101418 0.01";
    Dash Form::Pair, false, &[Text3], "dash 0.04,0.02";
    Cap Form::Word(&["butt", "round", "square"]), false, &[Text3], "cap round";
    Join Form::Word(&["miter", "round", "bevel"]), false, &[Text3], "join round";
    Shadow Form::Shadow, false, &[Text3], "shadow 0,0.02 0.05 #00000073";
    Rough Form::Number(0.0, 1.0, false), true, &[Box3, Sphere, Ground, Text3], "rough 0.6";
    Metal Form::Switch, false, &[Box3, Sphere, Ground, Text3], "metal 1";
    Look Form::Target(false), true, &[Camera, Area, Spot], "look 0,0.5,0";
    Lens Form::Number(1.0, 5000.0, false), true, &[Camera], "lens 50";
    Ortho Form::Number(0.0001, FAR, false), true, &[Camera], "ortho 3";
    Fstop Form::Number(0.0, 1000.0, false), true, &[Camera], "fstop 2.8";
    Focus Form::Target(true), true, &[Camera], "focus 2.5";
    Shutter Form::Number(0.0, 1.0, false), false, &[Camera], "shutter 0.5";
    Exposure Form::Number(0.0, 1000.0, false), true, &[Camera], "exposure 1";
    Tone Form::Word(&["agx", "neutral", "none"]), false, &[Camera], "tone agx";
    Power Form::Number(0.0, BIG, false), true, &[Sky, Sun, Area, Point, Spot], "power 100";
    Show Form::Word(&["yes", "no"]), false, &[Sky], "show yes";
    Azimuth Form::Number(-BIG, BIG, true), true, &[Sun], "azimuth 40";
    Elevation Form::Number(-90.0, 90.0, true), true, &[Sun], "elevation 45";
    Cone Form::Number(0.1, 179.0, true), true, &[Spot], "cone 40";
    Soft Form::Number(0.0, 1.0, false), true, &[Spot], "soft 0.3";
}

/// The properties that exist inside or outside a world.
pub(crate) fn table(inside: bool) -> &'static [Spec] {
    if inside { SPACE } else { FLAT }
}

impl Prop {
    pub fn name(self) -> &'static str {
        NAMES[self as usize].0
    }

    /// How this kind of object writes this property, if it has it.
    pub(crate) fn spec(self, kind: Kind) -> Option<&'static Spec> {
        let inside = kind.is_3d() || kind == World;
        let mut specs = table(inside).iter();
        specs.find(|s| s.prop == self && s.kinds.contains(&kind))
    }

    /// The property with this name, inside or outside a world.
    pub(crate) fn find(name: &str, inside: bool) -> Option<Prop> {
        let prop = NAMES.iter().find(|(n, _)| *n == name)?.1;
        table(inside).iter().any(|s| s.prop == prop).then_some(prop)
    }
}

/// Every property, or only those that can be animated, in the order of the reference.
pub fn property_names(animated: bool) -> Vec<&'static str> {
    NAMES
        .iter()
        .filter(|(_, p)| !animated || FLAT.iter().chain(SPACE).any(|s| s.prop == *p && s.animated))
        .map(|(n, _)| *n)
        .collect()
}

/// Words that cannot be names. Later words of 3D are missing, because 2D was frozen before them.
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
    ("circle", "sphere"),
    ("ball", "sphere"),
    ("cube", "box"),
    ("floor", "ground"),
    ("plane", "ground"),
    ("mesh", "model"),
    ("hdri", "sky"),
    ("environment", "sky"),
    ("turn", "rotate"),
    ("rotate", "turn"),
    ("rotation", "turn"),
    ("yaw", "turn"),
    ("pitch", "tilt"),
    ("target", "look"),
    ("look-at", "look"),
    ("fov", "lens"),
    ("aperture", "fstop"),
    ("roughness", "rough"),
    ("metallic", "metal"),
    ("metalness", "metal"),
    ("intensity", "power"),
    ("strength", "power"),
    ("animation", "clip"),
];

/// The closest of `words` to a misspelled one.
pub(crate) fn closest<'a>(word: &str, words: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let words: Vec<&str> = words.into_iter().collect();
    let lower = word.to_lowercase();
    if let Some(known) = OTHER_WORDS
        .iter()
        .filter(|(o, _)| *o == lower)
        .find_map(|(_, w)| words.iter().find(|x| *x == w))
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
