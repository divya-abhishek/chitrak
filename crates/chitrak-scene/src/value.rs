//! The values a property can have. `Display` writes them back in the scene language.
use std::fmt::{Display, Formatter, Result as Fmt};

/// Exact time in millionths of a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub i64);

impl Time {
    pub(crate) fn parse(s: &str) -> Option<Time> {
        let (whole, part) = s.split_once('.').unwrap_or((s, ""));
        if part.len() > 6 || s.starts_with('-') {
            return None;
        }
        let whole: i64 = whole.parse().ok().filter(|w| *w <= 1_000_000)?;
        Some(Time(
            whole * 1_000_000 + format!("{part:0<6}").parse::<i64>().ok()?,
        ))
    }
}

impl Display for Time {
    fn fmt(&self, f: &mut Formatter) -> Fmt {
        let (whole, part) = (self.0 / 1_000_000, format!("{:06}", self.0 % 1_000_000));
        let part = part.trim_end_matches('0');
        write!(
            f,
            "{whole}{}{part}s",
            if part.is_empty() { "" } else { "." }
        )
    }
}

/// Pixels, or a percentage of the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    pub value: f64,
    pub percent: bool,
}

impl Display for Length {
    fn fmt(&self, f: &mut Formatter) -> Fmt {
        write!(f, "{}{}", self.value, if self.percent { "%" } else { "" })
    }
}

/// sRGB with opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub(crate) fn parse(s: &str) -> Option<Color> {
        let hex = s
            .strip_prefix('#')
            .filter(|h| matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some(Color(
            if hex.len() == 6 { n << 8 | 255 } else { n }.to_be_bytes(),
        ))
    }
}

impl Display for Color {
    fn fmt(&self, f: &mut Formatter) -> Fmt {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02X}{g:02X}{b:02X}")?;
        if a < 255 {
            write!(f, "{a:02X}")
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub color: Color,
    /// Percent of the way along the gradient. `None` spreads stops evenly.
    pub at: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// Direction in degrees, as in CSS: 90 runs left to right.
    Angle(f64, Vec<Stop>),
    /// From one point of the object to another.
    Line([[Length; 2]; 2], Vec<Stop>),
    Radial(Vec<Stop>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Length(Length),
    Pair([Length; 2]),
    Dims([Length; 2]),
    Paint(Paint),
    Word(&'static str),
    File(String),
    Time(Time),
    Stroke(Color, f64),
    Shadow([Length; 2], f64, Color),
    /// Metres: x right, y up, z towards you.
    Place([f64; 3]),
    Solid([f64; 3]),
    /// The name of an object in the world.
    Name(String),
    /// The name of an animation in a model.
    Clip(String),
}

pub(crate) fn quoted(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter) -> Fmt {
        let stops = |s: &[Stop]| {
            s.iter()
                .map(|s| s.color.to_string() + &s.at.map_or(String::new(), |p| format!(" {p}%")))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Value::Number(n) => write!(f, "{n}"),
            Value::Length(l) => write!(f, "{l}"),
            Value::Pair([x, y]) => write!(f, "{x},{y}"),
            Value::Dims([w, h]) => write!(f, "{w}x{h}"),
            Value::Paint(Paint::Solid(c)) => write!(f, "{c}"),
            Value::Paint(Paint::Angle(a, s)) => write!(f, "linear {a}deg {}", stops(s)),
            Value::Paint(Paint::Line([[a, b], [c, d]], s)) => {
                write!(f, "linear {a},{b} to {c},{d} {}", stops(s))
            }
            Value::Paint(Paint::Radial(s)) => write!(f, "radial {}", stops(s)),
            Value::Word(w) => f.write_str(w),
            Value::File(p) => f.write_str(&quoted(p)),
            Value::Time(t) => write!(f, "{t}"),
            Value::Stroke(c, w) => write!(f, "{c} {w}"),
            Value::Shadow([x, y], b, c) => write!(f, "{x},{y} {b} {c}"),
            Value::Place([x, y, z]) => write!(f, "{x},{y},{z}"),
            Value::Solid([x, y, z]) => write!(f, "{x}x{y}x{z}"),
            Value::Name(n) => f.write_str(n),
            Value::Clip(c) => f.write_str(&quoted(c)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ease {
    Linear,
    In,
    #[default]
    Out,
    InOut,
    Step,
}

impl Ease {
    pub const NAMES: [(&'static str, Ease); 5] = [
        ("linear", Ease::Linear),
        ("in", Ease::In),
        ("out", Ease::Out),
        ("in-out", Ease::InOut),
        ("step", Ease::Step),
    ];
}

/// One point of an animation. `ease` describes the move that arrives here.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub time: Time,
    pub value: Value,
    pub ease: Ease,
}

impl Display for Key {
    fn fmt(&self, f: &mut Formatter) -> Fmt {
        write!(f, "{} {}", self.time, self.value)?;
        match Ease::NAMES.iter().find(|(_, e)| *e == self.ease) {
            Some((name, _)) if self.ease != Ease::Out => write!(f, " ease {name}"),
            _ => Ok(()),
        }
    }
}
