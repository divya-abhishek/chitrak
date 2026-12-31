//! Reads the text form, line by line. Every line with a mistake is reported.
use std::collections::BTreeMap;

use crate::lex::{Problem, Token, Unit, lex};
use crate::props::{Form, Prop, RESERVED, closest, table};
use crate::value::{Color, Ease, Key, Length, Paint, Stop, Time, Value};
use crate::{Error, Kind, MAX_DEPTH, MAX_SECONDS, MAX_SIDE, Object, Scene};

type Lets = BTreeMap<String, Token>;
type Check<T> = Result<T, Problem>;

const SETTINGS: [&str; 5] = ["size", "fps", "length", "background", "font"];

fn problem<T>(message: impl Into<String>, fix: impl Into<String>) -> Check<T> {
    Err((message.into(), fix.into()))
}

/// Walks over the words of one line.
pub(crate) struct Cursor<'a> {
    tokens: Vec<Token>,
    next: usize,
    lets: &'a Lets,
}

impl<'a> Cursor<'a> {
    pub fn new(line: &str, lets: &'a Lets) -> Check<Self> {
        Ok(Cursor {
            tokens: lex(line)?,
            next: 0,
            lets,
        })
    }

    pub fn done(&self) -> bool {
        self.next == self.tokens.len()
    }

    /// The next word as written.
    fn raw(&self) -> Option<&Token> {
        self.tokens.get(self.next)
    }

    /// The next word, with the value of a `let` name filled in.
    fn peek(&self) -> Option<&Token> {
        match self.raw() {
            Some(Token::Word(w)) => self.lets.get(w).or(self.raw()),
            t => t,
        }
    }

    fn word(&self) -> Option<&str> {
        match self.raw() {
            Some(Token::Word(w)) => Some(w),
            _ => None,
        }
    }

    fn eat(&mut self, token: &Token) -> bool {
        let found = self.raw() == Some(token);
        self.next += usize::from(found);
        found
    }

    fn mark(&mut self, c: char) -> bool {
        self.eat(&Token::Mark(c))
    }

    /// Takes the next word if `pick` accepts it. Otherwise says what was expected.
    fn take<T>(
        &mut self,
        expected: &str,
        example: &str,
        pick: impl Fn(&Token) -> Option<T>,
    ) -> Check<T> {
        match self.peek().map(|t| (pick(t), t)) {
            Some((Some(value), _)) => {
                self.next += 1;
                Ok(value)
            }
            Some((None, Token::Word(w))) => problem(
                format!("expected {expected}, but found {w}"),
                match closest(w, self.lets.keys().map(String::as_str)) {
                    Some(near) => format!("Did you mean {near}?"),
                    None if w.starts_with("let")
                        || RESERVED.contains(&w.as_str())
                        || Prop::find(w, false).is_some()
                        || Prop::find(w, true).is_some() =>
                    {
                        format!("Write it like this: {example}")
                    }
                    None => format!(
                        "Write it like this: {example}. If {w} is a name of yours, add a line above: let {w} = ..."
                    ),
                },
            ),
            Some((None, t)) => problem(
                format!("expected {expected}, but found {t}"),
                format!("Write it like this: {example}"),
            ),
            None => problem(
                format!("expected {expected}, but the line ends"),
                format!("Write it like this: {example}"),
            ),
        }
    }

    fn time(&mut self, example: &str) -> Check<Time> {
        let time = self.take("a time in seconds, such as 1s", example, |t| {
            if let Token::Time(t) = t {
                Some(*t)
            } else {
                None
            }
        })?;
        if time.0 > MAX_SECONDS * 1_000_000 {
            problem(
                format!("{time} is after the longest possible video"),
                format!("Use a time up to {MAX_SECONDS}s"),
            )
        } else {
            Ok(time)
        }
    }

    fn color(&mut self, example: &str) -> Check<Color> {
        self.take("a colour such as #FF5A00", example, |t| {
            if let Token::Color(c) = t {
                Some(*c)
            } else {
                None
            }
        })
    }

    fn number(
        &mut self,
        name: &str,
        example: &str,
        low: f64,
        high: f64,
        degrees: bool,
    ) -> Check<f64> {
        let n = self.take(&format!("a number for {name}"), example, |t| match t {
            Token::Number(n, Unit::None) => Some(*n),
            Token::Number(n, Unit::Deg) if degrees => Some(*n),
            Token::Number(n, Unit::Px) if !degrees => Some(*n),
            _ => None,
        })?;
        if (low..=high).contains(&n) {
            Ok(n)
        } else {
            problem(
                format!("{name} cannot be {n}"),
                format!("Use a number from {low} to {high}"),
            )
        }
    }

    /// A number inside a world, where nothing is measured in pixels.
    fn metres(&mut self, name: &str, example: &str, low: f64, high: f64) -> Check<f64> {
        if let Some(Token::Number(n, Unit::Px)) = self.peek() {
            return problem(
                format!("{name} is in metres inside a world, but found {n}px"),
                format!("Remove px and write metres: {example}"),
            );
        }
        self.number(name, example, low, high, false)
    }

    fn place(&mut self, name: &str, example: &str) -> Check<[f64; 3]> {
        let mut place = [0.0; 3];
        for (i, n) in place.iter_mut().enumerate() {
            if i > 0 && !self.mark(',') {
                return problem(
                    format!("{name} needs three numbers inside a world: x,y,z"),
                    format!("Write it like this: {example}"),
                );
            }
            *n = self.metres(name, example, -1e5, 1e5)?;
        }
        Ok(place)
    }

    fn length(&mut self, name: &str, example: &str) -> Check<Length> {
        self.take(&format!("a number for {name}"), example, |t| match t {
            Token::Number(value, Unit::None | Unit::Px) => Some(Length {
                value: *value,
                percent: false,
            }),
            Token::Number(value, Unit::Percent) => Some(Length {
                value: *value,
                percent: true,
            }),
            _ => None,
        })
    }

    fn pair(&mut self, name: &str, example: &str) -> Check<[Length; 2]> {
        let first = self.length(name, example)?;
        if !self.mark(',') {
            let found = self.raw().map_or("nothing".into(), Token::to_string);
            return problem(
                format!("{name} needs a comma after {first}, but found {found}"),
                format!("Write it like this: {example}"),
            );
        }
        Ok([first, self.length(name, example)?])
    }

    fn stops(&mut self, example: &str) -> Check<Vec<Stop>> {
        let mut stops: Vec<Stop> = vec![];
        loop {
            let color = self.color(example)?;
            let at = match self.peek() {
                Some(Token::Number(n, Unit::Percent)) => Some(*n),
                _ => None,
            };
            self.next += usize::from(at.is_some());
            let before = stops.iter().rev().find_map(|s| s.at).unwrap_or(0.0);
            if at.is_some_and(|at| at < before || at > 100.0) {
                return problem(
                    "the places of a gradient's colours must rise from 0% to 100%",
                    format!("Write it like this: {example}"),
                );
            }
            stops.push(Stop { color, at });
            if !self.mark(',') {
                break;
            }
        }
        if stops.len() < 2 {
            problem(
                "a gradient needs at least two colours",
                format!("Write it like this: {example}"),
            )
        } else {
            Ok(stops)
        }
    }

    fn paint(&mut self) -> Check<Paint> {
        const LINEAR: &str = "fill linear 90deg #F4EFE6, #F2C14E";
        if self.eat(&Token::Word("radial".into())) {
            return Ok(Paint::Radial(self.stops("fill radial #F4EFE6, #1FB5A8")?));
        }
        if !self.eat(&Token::Word("linear".into())) {
            return Ok(Paint::Solid(self.color("fill #FF5A00")?));
        }
        if let Some(Token::Number(angle, Unit::Deg)) = self.peek().cloned() {
            self.next += 1;
            return Ok(Paint::Angle(angle, self.stops(LINEAR)?));
        }
        const POINTS: &str =
            "fill linear 90deg #F4EFE6, #F2C14E or fill linear 0%,0% to 100%,100% #F4EFE6, #F2C14E";
        let from = self.pair("a gradient", POINTS)?;
        if !self.eat(&Token::Word("to".into())) {
            return problem(
                "a gradient between two points needs the word to",
                format!("Write it like this: {POINTS}"),
            );
        }
        Ok(Paint::Line(
            [from, self.pair("a gradient", POINTS)?],
            self.stops(POINTS)?,
        ))
    }

    /// The value of one property.
    pub fn value(&mut self, prop: Prop, kind: Kind) -> Check<Value> {
        let spec = prop.spec(kind).expect("property() was asked first");
        let (name, example, inside) = (prop.name(), spec.example, kind.is_3d());
        let sides = |t: &Token| match t {
            Token::Number(n, Unit::None) => Some([*n; 3]),
            Token::Solid(s) => Some(*s),
            _ => None,
        };
        let flat = |t: &Token| match t {
            Token::Number(value, Unit::None) => Some([*value; 2]),
            Token::Dims([w, h]) if !w.percent && !h.percent => Some([w.value, h.value]),
            _ => None,
        };
        let in_metres = |sides: &[f64]| {
            if sides.iter().all(|s| (0.0..=1e5).contains(s)) {
                return Ok(());
            }
            problem(
                "each side must be from 0 to 100000 metres",
                format!("Write it like this: {example}"),
            )
        };
        if let (true, Some(Token::Number(n, Unit::Px))) = (inside, self.peek()) {
            return problem(
                format!("{name} is in metres inside a world, but found {n}px"),
                format!("Remove px and write metres: {example}"),
            );
        }
        Ok(match spec.form {
            Form::Place => Value::Place(self.place(name, example)?),
            Form::Target(distance) => match self.peek() {
                Some(Token::Word(w)) => {
                    let name = w.clone();
                    self.next += 1;
                    Value::Name(name)
                }
                // In `focus: 1s 3, 2s 4` the comma ends the value, so look one word further.
                _ if distance
                    && !matches!(
                        (
                            self.tokens.get(self.next + 1),
                            self.tokens.get(self.next + 2),
                        ),
                        (Some(Token::Mark(',')), t) if !matches!(t, Some(Token::Time(_)))
                    ) =>
                {
                    Value::Number(self.metres(name, example, 0.0001, 1e5)?)
                }
                _ => Value::Place(self.place(name, example)?),
            },
            Form::Solid => {
                let s = self.take("three sides such as 1x0.5x1, or one number", example, sides)?;
                in_metres(&s)?;
                Value::Solid(s)
            }
            Form::Flat => {
                let s = self.take("two sides such as 2x1, or one number", example, flat)?;
                in_metres(&s)?;
                Value::Dims(s.map(|value| Length {
                    value,
                    percent: false,
                }))
            }
            Form::Color => {
                if matches!(self.word(), Some("linear" | "radial")) {
                    return problem(
                        format!("a {} cannot have a gradient", kind.name()),
                        format!("Use one colour, such as {example}"),
                    );
                }
                Value::Paint(Paint::Solid(self.color(example)?))
            }
            Form::Switch => {
                let n = self.number(name, example, -1e6, 1e6, false)?;
                if n != 0.0 && n != 1.0 {
                    return problem(format!("{name} cannot be {n}"), "Use 0 or 1");
                }
                Value::Number(n.abs())
            }
            Form::Clip => {
                if self.eat(&Token::Word("none".into())) {
                    return Ok(Value::Word("none"));
                }
                Value::Clip(self.take(
                    "the name of an animation in quotes, or none",
                    example,
                    |t| {
                        if let Token::Text(t) = t {
                            Some(t.clone())
                        } else {
                            None
                        }
                    },
                )?)
            }
            Form::Number(low, high, degrees) => {
                Value::Number(self.number(name, example, low, high, degrees)?)
            }
            Form::Length(low) => {
                let l = self.length(name, example)?;
                if l.value < low {
                    return problem(format!("{name} cannot be {l}"), "Use 0 or more");
                }
                Value::Length(l)
            }
            Form::Pair => {
                let pair = self.pair(name, example)?;
                if prop == Prop::Dash
                    && (pair.iter().any(|l| l.percent || l.value < 0.0)
                        || pair.iter().all(|l| l.value == 0.0))
                {
                    return problem(
                        "dash needs a line length and a gap length in pixels",
                        format!("Write it like this: {example}"),
                    );
                }
                Value::Pair(pair)
            }
            Form::Size if matches!(kind, Kind::Text | Kind::Circle) => {
                Value::Number(self.number("size", "size 96", 0.0, MAX_SIDE, false)?)
            }
            Form::Size => {
                let dims = self.take("a width and a height such as 480x80", example, |t| {
                    if let Token::Dims(d) = t {
                        Some(*d)
                    } else {
                        None
                    }
                })?;
                if dims.iter().any(|l| l.value < 0.0) {
                    return problem(
                        "size cannot be negative",
                        format!("Write it like this: {example}"),
                    );
                }
                Value::Dims(dims)
            }
            Form::Paint => Value::Paint(self.paint()?),
            Form::Word(words) => {
                let list = words.join(", ");
                let pick = |t: &Token| {
                    if let Token::Word(w) = t {
                        words.iter().find(|x| *x == w).copied()
                    } else {
                        None
                    }
                };
                let found = self.raw().map_or("nothing".into(), Token::to_string);
                match self.raw().and_then(pick) {
                    Some(word) => {
                        self.next += 1;
                        Value::Word(word)
                    }
                    None => {
                        return problem(
                            format!("{name} cannot be {found}"),
                            format!("Use one of: {list}"),
                        );
                    }
                }
            }
            Form::File => Value::File(self.take("a file name in quotes", example, |t| {
                if let Token::Text(t) = t {
                    Some(t.clone())
                } else {
                    None
                }
            })?),
            Form::Time => Value::Time(self.time(example)?),
            Form::Stroke => Value::Stroke(
                self.color(example)?,
                if inside {
                    self.metres("the stroke width", example, 0.0, 10_000.0)?
                } else {
                    self.number("the stroke width", example, 0.0, 10_000.0, false)?
                },
            ),
            Form::Shadow => {
                let offset = self.pair(name, example)?;
                Value::Shadow(
                    offset,
                    self.number("the shadow's softness", example, 0.0, 1000.0, false)?,
                    self.color(example)?,
                )
            }
        })
    }

    pub fn keys(&mut self, prop: Prop, kind: Kind) -> Check<Vec<Key>> {
        let spec = prop.spec(kind).expect("property() was asked first");
        let name = prop.name();
        if !spec.animated {
            return problem(
                format!("{name} cannot be animated"),
                format!("Write one value without a colon, such as {}", spec.example),
            );
        }
        let (start, end) = match spec.form {
            Form::Paint | Form::Color => ("#FF5A00", "#1FB5A8"),
            Form::Place | Form::Target(false) => ("0,0,0", "1,0,0"),
            Form::Solid => ("0x1x1", "1x1x1"),
            Form::Flat => ("0x1", "2x1"),
            Form::Pair => ("0,0", "960,540"),
            Form::Size if matches!(kind, Kind::Box | Kind::Image) => ("0x80", "480x80"),
            _ => ("0", "1"),
        };
        let example = format!("{name}: 0s {start}, 1s {end} ease in-out");
        let mut keys: Vec<Key> = vec![];
        loop {
            let time = self.time(&example)?;
            let value = self.value(prop, kind)?;
            if matches!(
                value,
                Value::Paint(Paint::Angle(..) | Paint::Line(..) | Paint::Radial(_))
            ) {
                return problem(
                    "a gradient cannot be animated",
                    "Animate a plain colour, or fade between two objects with opacity",
                );
            }
            let mut ease = Ease::default();
            if self.eat(&Token::Word("ease".into())) {
                let found = self.raw().map_or("nothing".into(), Token::to_string);
                let known = Ease::NAMES.iter().find(|(n, _)| *n == found);
                let names = Ease::NAMES.map(|(n, _)| n).join(", ");
                let Some((_, e)) = known else {
                    return problem(
                        format!("ease cannot be {found}"),
                        format!("Use one of: {names}"),
                    );
                };
                if keys.is_empty() && *e != Ease::Out {
                    return problem(
                        "the first time of an animation has no move before it, so ease does nothing here",
                        "Move ease to the value where the move ends",
                    );
                }
                (ease, self.next) = (*e, self.next + 1);
            }
            if let Some(last) = keys.last().filter(|k| k.time >= time) {
                return problem(
                    format!(
                        "{time} comes after {} in the list, but not in time",
                        last.time
                    ),
                    "Put the times in order, each one later than the one before",
                );
            }
            keys.push(Key { time, value, ease });
            if self.done() {
                return Ok(keys);
            }
            if !self.mark(',') {
                let found = self.raw().map_or(String::new(), Token::to_string);
                return problem(
                    format!("{found} does not belong here"),
                    format!("Put a comma between two times: {example}"),
                );
            }
        }
    }
}

/// Finds a property by name and checks that this kind of object has it.
pub(crate) fn property(name: &str, kind: Kind) -> Check<Prop> {
    let inside = kind.is_3d() || kind == Kind::World;
    let own = || {
        table(inside)
            .iter()
            .filter(|s| s.kinds.contains(&kind))
            .map(|s| s.prop.name())
    };
    let Some(prop) = Prop::find(name, inside) else {
        return problem(
            format!("{} has no property called {name}", kind.name()),
            closest(name, own()).map_or_else(
                || format!("Use one of: {}", own().collect::<Vec<_>>().join(", ")),
                |near| format!("Did you mean {near}?"),
            ),
        );
    };
    if prop.spec(kind).is_none() {
        let names: Vec<_> = table(inside)
            .iter()
            .filter(|s| s.prop == prop)
            .flat_map(|s| s.kinds)
            .map(|k| k.name())
            .collect();
        return problem(
            format!("{} has no {name}", kind.name()),
            format!("Remove it. {name} works on: {}", names.join(", ")),
        );
    }
    Ok(prop)
}

/// Checks that need the whole object.
pub(crate) fn finish(o: &mut Object, font: Option<&str>) -> Check<()> {
    let has = |p: Prop| o.set.contains_key(&p) || o.animate.contains_key(&p);
    let kind = o.kind.name();
    let need = |what: &str, example: &str| {
        problem(
            format!("this {kind} has no {what}"),
            format!("Add {what}, such as {example}"),
        )
    };
    let both = |a: Prop, b: Prop| {
        if !has(a) || !has(b) {
            return Ok(());
        }
        problem(
            format!("{} and {} cannot be used together", a.name(), b.name()),
            "Keep one of them",
        )
    };
    let placed = [Prop::At, Prop::X, Prop::Y, Prop::Z].into_iter().any(has);
    match o.kind {
        Kind::Model => both(Prop::Fit, Prop::Scale)?,
        Kind::Camera => {
            both(Prop::Lens, Prop::Ortho)?;
            both(Prop::Fstop, Prop::Ortho)?;
            both(Prop::Focus, Prop::Ortho)?;
        }
        Kind::Area | Kind::Point | Kind::Spot if !placed => return need("at", "at 2,3,2"),
        Kind::Area | Kind::Spot if !has(Prop::Look) => return need("look", "look 0,0,0"),
        Kind::Box3 | Kind::Sphere | Kind::Text3 if !has(Prop::Size) => {
            return need("size", "size 0.5");
        }
        Kind::Image3 if !has(Prop::Size) => return need("size", "size 2x1"),
        Kind::Box3 | Kind::Sphere | Kind::Ground if !has(Prop::Fill) => {
            return need("fill", "fill #FF5A00");
        }
        Kind::Text3 if !has(Prop::Fill) && (!has(Prop::Stroke) || has(Prop::Depth)) => {
            return need("fill", "fill #FF5A00");
        }
        Kind::Text3 if has(Prop::Depth) => {
            use Prop::{Blur, Cap, Dash, Join, Opacity, Shadow, Stroke};
            let flat = [Stroke, Dash, Cap, Join, Shadow, Blur, Opacity];
            if let Some(p) = flat.into_iter().find(|p| has(*p)) {
                return problem(
                    format!("a solid text has no {}", p.name()),
                    format!("Remove {}, or remove depth to make the text flat", p.name()),
                );
            }
            if !matches!(
                o.set.get(&Prop::Fill),
                None | Some(Value::Paint(Paint::Solid(_)))
            ) {
                return problem(
                    "a solid text cannot have a gradient",
                    "Use one colour, or remove depth to make the text flat",
                );
            }
        }
        Kind::Text3 => {
            if let Some(p) = [Prop::Rough, Prop::Metal].into_iter().find(|p| has(*p)) {
                return problem(
                    format!("{} works only on a solid text", p.name()),
                    "Add depth 0.1 to make the text solid, or remove it",
                );
            }
        }
        _ => {}
    }
    let sized = has(Prop::Size) || has(Prop::Width) && has(Prop::Height);
    if matches!(o.kind, Kind::Text | Kind::Box | Kind::Circle) && !sized {
        return problem(
            format!("this {kind} has no size"),
            format!(
                "Add a size, such as {}",
                if o.kind == Kind::Box {
                    "size 480x80"
                } else {
                    "size 96"
                }
            ),
        );
    }
    if matches!(o.kind, Kind::Text | Kind::Box | Kind::Circle | Kind::Path)
        && !o.mask
        && !has(Prop::Fill)
        && !has(Prop::Stroke)
    {
        return problem(
            format!("this {kind} has no fill or stroke, so nothing would be drawn"),
            "Add a colour, such as fill #FF5A00",
        );
    }
    if let Some(p) = [Prop::Dash, Prop::Cap, Prop::Join]
        .into_iter()
        .find(|p| has(*p) && !has(Prop::Stroke))
    {
        return problem(
            format!("{} needs a stroke", p.name()),
            "Add a stroke, such as stroke #101418 8",
        );
    }
    if let Some(Value::Time(end)) = o.set.get(&Prop::End) {
        let start = if let Some(Value::Time(t)) = o.set.get(&Prop::Start) {
            *t
        } else {
            Time(0)
        };
        if *end <= start {
            return problem(
                format!("the end, {end}, is not after the start, {start}"),
                format!("Set end to a time after {start}"),
            );
        }
    }
    if o.objects.iter().filter(|c| c.mask).count() > 1 {
        return problem(
            "this group has more than one mask",
            "Keep one mask here, and put another group with the second mask inside this one",
        );
    }
    if o.kind.is_text() && !has(Prop::Font) {
        let Some(font) = font else {
            return problem(
                "this text has no font",
                "Add a line at the top, such as font \"fonts/Inter.ttf\"",
            );
        };
        o.set.insert(Prop::Font, Value::File(font.into()));
    }
    Ok(())
}

/// Checks that need the whole scene.
pub(crate) fn whole(objects: &[Object]) -> Vec<Error> {
    fn walk<'a>(list: &'a [Object], all: &mut Vec<&'a Object>) {
        for o in list {
            all.push(o);
            walk(&o.objects, all);
        }
    }
    let (mut errors, mut all) = (vec![], vec![]);
    for world in objects.iter().filter(|o| o.kind == Kind::World) {
        all.push(world);
        walk(&world.objects, &mut all);
    }
    // What is inside a second world is not worth a message of its own.
    let worlds = objects.iter().filter(|o| o.kind == Kind::World).count();
    let single: &[Kind] = if worlds > 1 {
        &[Kind::World]
    } else {
        &[Kind::Camera, Kind::Sky]
    };
    for &kind in single {
        for o in all.iter().filter(|o| o.kind == kind).skip(1) {
            errors.push(Error::new(
                o.line,
                format!("the scene already has a {}", kind.name()),
                format!("Keep one {}", kind.name()),
            ));
        }
    }
    let names = || {
        let inside = all.iter().filter(|o| o.kind != Kind::World);
        inside.filter_map(|o| o.name.as_deref())
    };
    for o in &all {
        let keys = o
            .animate
            .iter()
            .flat_map(|(p, k)| k.iter().map(move |k| (p, &k.value)));
        for (prop, value) in o.set.iter().chain(keys) {
            let Value::Name(name) = value else { continue };
            if o.name.as_ref() == Some(name) {
                errors.push(Error::new(
                    o.line,
                    format!("this {} cannot {} at itself", o.kind.name(), prop.name()),
                    "Use the name of another object, or a place such as 0,0.5,0",
                ));
            } else if !names().any(|n| n == name) {
                errors.push(Error::new(
                    o.line,
                    format!("{} needs an object called {name} in the world", prop.name()),
                    match closest(name, names()) {
                        Some(near) => format!("Did you mean {near}?"),
                        None => format!(
                            "Name an object in the world, such as {name} = model \"file.glb\", or write a place such as 0,0.5,0"
                        ),
                    },
                ));
            }
        }
    }
    errors
}

/// Scene settings, shared with the JSON form.
#[derive(Default)]
pub(crate) struct Settings {
    pub size: Option<[u32; 2]>,
    pub fps: Option<[u32; 2]>,
    pub length: Option<Time>,
    pub background: Option<Color>,
    pub font: Option<String>,
}

impl Settings {
    pub fn read(&mut self, name: &str, c: &mut Cursor) -> Check<()> {
        let twice = match name {
            "size" => self.size.is_some(),
            "fps" => self.fps.is_some(),
            "length" => self.length.is_some(),
            "background" => self.background.is_some(),
            _ => self.font.is_some(),
        };
        if twice {
            return problem(
                format!("the scene already has a {name}"),
                format!(
                    "Keep one {name} line. To set the {name} of an object, indent it under that object"
                ),
            );
        }
        match name {
            "size" => {
                let example = "size 1920x1080";
                let dims = c.take("a width and a height such as 1920x1080", example, |t| {
                    if let Token::Dims(d) = t {
                        Some(*d)
                    } else {
                        None
                    }
                })?;
                if dims.iter().any(|l| {
                    l.percent || l.value < 1.0 || l.value > MAX_SIDE || l.value.fract() != 0.0
                }) {
                    return problem(
                        format!("the scene cannot be {}x{}", dims[0], dims[1]),
                        format!("Use whole pixels from 1 to {MAX_SIDE} for each side"),
                    );
                }
                self.size = Some(dims.map(|l| l.value as u32));
            }
            "fps" => {
                let whole = |c: &mut Cursor| {
                    c.take("a frame rate such as 30", "fps 30", |t| {
                        if let Token::Number(n, Unit::None) = t {
                            Some(*n)
                        } else {
                            None
                        }
                    })
                };
                let top = whole(c)?;
                let bottom = if c.mark('/') { whole(c)? } else { 1.0 };
                if top.fract() != 0.0
                    || bottom.fract() != 0.0
                    || bottom < 1.0
                    || !(1.0..=240.0).contains(&(top / bottom))
                {
                    return problem(
                        "this frame rate cannot be used",
                        "Use whole numbers from 1 to 240, or a fraction such as 30000/1001 for 29.97",
                    );
                }
                self.fps = Some([top as u32, bottom as u32]);
            }
            "length" => {
                let t = c.time("length 5s")?;
                if t.0 == 0 {
                    return problem(
                        "the scene cannot be 0s long",
                        "Write it like this: length 5s",
                    );
                }
                self.length = Some(t);
            }
            "background" => {
                self.background = Some(if c.eat(&Token::Word("transparent".into())) {
                    Color([0; 4])
                } else {
                    c.color("background #101418 or background transparent")?
                });
            }
            _ => {
                self.font =
                    Some(
                        c.take("a font file in quotes", "font \"fonts/Inter.ttf\"", |t| {
                            if let Token::Text(t) = t {
                                Some(t.clone())
                            } else {
                                None
                            }
                        })?,
                    );
            }
        }
        Ok(())
    }

    /// The finished scene, or what is still missing.
    pub fn scene(&self, objects: Vec<Object>) -> Result<Scene, Vec<Error>> {
        let missing = |name: &str, example: &str| {
            Error::new(
                0,
                format!("the scene has no {name}"),
                format!("Add a line at the top: {example}"),
            )
        };
        match (self.size, self.fps, self.length) {
            (Some(size), Some(fps), Some(length)) => Ok(Scene {
                size,
                fps,
                length,
                background: self.background.unwrap_or(Color([0, 0, 0, 255])),
                objects,
            }),
            _ => Err([
                (self.size.is_none(), "size", "size 1920x1080"),
                (self.fps.is_none(), "fps", "fps 30"),
                (self.length.is_none(), "length", "length 5s"),
            ]
            .into_iter()
            .filter(|(gone, ..)| *gone)
            .map(|(_, name, example)| missing(name, example))
            .collect()),
        }
    }
}

/// An object whose indented lines are still being read.
struct Open {
    indent: usize,
    /// How far its own lines are indented, once the first one was seen.
    body: Option<usize>,
    object: Object,
    /// Has a mistake already, so leave out mistakes that follow from it.
    bad: bool,
    /// Not even the kind is known: ignore everything below it.
    unknown: bool,
}

struct Reader<'s> {
    set: &'s [(String, String)],
    lets: Lets,
    names: Vec<String>,
    settings: Settings,
    open: Vec<Open>,
    objects: Vec<Object>,
    errors: Vec<Error>,
}

pub(crate) fn read(text: &str, set: &[(String, String)]) -> Result<Scene, Vec<Error>> {
    let mut r = Reader {
        set,
        lets: Lets::new(),
        names: vec![],
        settings: Settings::default(),
        open: vec![],
        objects: vec![],
        errors: vec![],
    };
    // The scene's font counts for texts above it too.
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if let Err((message, fix)) = r.line(i + 1, line) {
            r.errors.push(Error::new(i + 1, message, fix));
        }
    }
    r.close(0);
    fonts(&mut r.objects, r.settings.font.as_deref(), &mut r.errors);
    for (name, _) in set.iter().filter(|(n, _)| !r.lets.contains_key(n)) {
        let near = closest(name, r.lets.keys().map(String::as_str)).map_or_else(
            || format!("Add a line to the scene: let {name} = ..."),
            |n| format!("Did you mean {n}?"),
        );
        r.errors.push(Error::new(
            0,
            format!("the scene has no let line for {name}"),
            near,
        ));
    }
    if r.errors.is_empty() {
        r.errors = whole(&r.objects);
    }
    let scene = r.settings.scene(r.objects);
    match scene {
        Ok(scene) if r.errors.is_empty() => Ok(scene),
        Ok(_) => {
            r.errors.sort_by_key(|e| e.line);
            Err(r.errors)
        }
        Err(missing) => {
            // A setting with a mistake on its own line is not missing as well.
            if r.errors.is_empty() {
                r.errors = missing;
            }
            r.errors.sort_by_key(|e| e.line);
            Err(r.errors)
        }
    }
}

fn fonts(objects: &mut [Object], font: Option<&str>, errors: &mut Vec<Error>) {
    for o in objects {
        if o.kind.is_text() && !o.set.contains_key(&Prop::Font) {
            match font {
                Some(f) => _ = o.set.insert(Prop::Font, Value::File(f.into())),
                None => errors.push(Error::new(
                    o.line,
                    "this text has no font",
                    "Add a line at the top, such as font \"fonts/Inter.ttf\"",
                )),
            }
        }
        fonts(&mut o.objects, font, errors);
    }
}

impl Reader<'_> {
    /// Finishes every open object indented at least this far.
    fn close(&mut self, indent: usize) {
        while let Some(mut open) = self.open.pop_if(|o| o.indent >= indent) {
            if !open.bad && !open.unknown {
                // The font is filled in at the end, when the whole scene was read.
                if let Err((message, fix)) = finish(&mut open.object, Some("")) {
                    self.errors.push(Error::new(open.object.line, message, fix));
                }
                if open.object.set.get(&Prop::Font) == Some(&Value::File(String::new())) {
                    open.object.set.remove(&Prop::Font);
                }
            }
            match self.open.last_mut() {
                Some(parent) => parent.object.objects.push(open.object),
                None => self.objects.push(open.object),
            }
        }
    }

    fn line(&mut self, number: usize, line: &str) -> Check<()> {
        let indent = line.len() - line.trim_start_matches(' ').len();
        let content = &line[indent..];
        if content.trim().is_empty() || content.trim_start().starts_with("//") {
            return Ok(());
        }
        self.close(indent);
        if self.open.last().is_some_and(|o| o.unknown) {
            return Ok(());
        }
        let result = if content.starts_with('\t') {
            problem(
                "this line starts with a tab",
                "Indent with spaces, such as 2 spaces",
            )
        } else {
            self.statement(number, indent, content)
        };
        // Whatever is indented below a line that could not be read is skipped.
        if result.is_err()
            && self
                .open
                .last()
                .is_none_or(|o| o.indent < indent && o.object.line != number)
        {
            let object = blank(Kind::Group, number);
            self.open.push(Open {
                indent,
                body: None,
                object,
                bad: true,
                unknown: true,
            });
        }
        result
    }

    fn statement(&mut self, number: usize, indent: usize, content: &str) -> Check<()> {
        match self.open.last_mut() {
            Some(parent) => {
                let body = *parent.body.get_or_insert(indent);
                if body != indent {
                    return problem(
                        "this line does not line up with the lines above it",
                        format!(
                            "Indent it with {body} spaces, like the others in this {}",
                            parent.object.kind.name()
                        ),
                    );
                }
            }
            None if indent > 0 => {
                return problem(
                    "this line is indented, but there is no object above it",
                    "Move it to the left edge",
                );
            }
            None => {}
        }
        let lets = std::mem::take(&mut self.lets);
        let result =
            Cursor::new(content, &lets).and_then(|mut c| self.words(number, indent, &mut c));
        self.lets = lets;
        if let Some((name, token)) = result? {
            self.lets.insert(name, token);
        }
        Ok(())
    }

    /// Returns the name and value of a `let` line.
    fn words(
        &mut self,
        number: usize,
        indent: usize,
        c: &mut Cursor,
    ) -> Check<Option<(String, Token)>> {
        let first = c.word().unwrap_or("").to_string();
        if indent == 0 && first == "let" {
            c.next += 1;
            return self.let_line(c).map(Some);
        }
        if indent == 0 && SETTINGS.contains(&first.as_str()) {
            while !c.done() {
                let name = c.word().unwrap_or("").to_string();
                if !SETTINGS.contains(&name.as_str()) {
                    return problem(
                        format!("{} is not a scene setting", c.tokens[c.next]),
                        format!("Use one of: {}", SETTINGS.join(", ")),
                    );
                }
                c.next += 1;
                self.settings.read(&name, c)?;
            }
            return Ok(None);
        }
        let inside = self.open.iter().any(|o| o.object.kind == Kind::World);
        let mut name = None;
        if c.tokens.get(1) == Some(&Token::Mark('=')) {
            let word = c.word().unwrap_or("");
            if inside && (Prop::find(word, true).is_some() || Kind::words(true).contains(&word)) {
                return problem(
                    format!("{word} is a word of the scene language"),
                    format!("Choose another name, such as my-{word}"),
                );
            }
            name = Some(self.new_name(c, "title = text \"Hi\"")?);
            c.next += 1;
        }
        let mask = c.eat(&Token::Word("mask".into()));
        let word = c.word().unwrap_or("").to_string();
        if word == "world" && !self.open.is_empty() {
            return problem(
                "a world cannot be inside another object",
                "Move the line world to the left edge",
            );
        }
        if mask && inside {
            return problem(
                "a mask does not work inside a world",
                "Use it on 2D objects, outside the world",
            );
        }
        let has = |inside| Kind::words(inside).contains(&word.as_str());
        if !inside && has(true) && !has(false) {
            return problem(
                format!("{word} works only inside a world"),
                format!("Add a line world at the left edge, and indent the {word} under it"),
            );
        }
        let kind = if inside && word == "light" {
            let sort = match c.tokens.get(c.next + 1) {
                Some(Token::Word(w)) => w.clone(),
                _ => String::new(),
            };
            let kind = Kind::find(&format!("light {sort}"), true);
            if kind.is_none() {
                const SORTS: [&str; 4] = ["sun", "area", "point", "spot"];
                let known = Prop::find(&sort, true).is_some() || sort.is_empty();
                return problem(
                    if known {
                        "this light does not say which kind it is".into()
                    } else {
                        format!("there is no light called {sort}")
                    },
                    match closest(&sort, SORTS).filter(|_| !known) {
                        Some(near) => format!("Did you mean light {near}?"),
                        None => format!("Write one of these after light: {}", SORTS.join(", ")),
                    },
                );
            }
            c.next += 1;
            kind
        } else {
            Kind::find(&word, inside)
        };
        let Some(kind) = kind else {
            if inside && Kind::find(&word, false).is_some() {
                return problem(
                    format!("there is no {word} inside a world"),
                    match closest(&word, Kind::words(true)) {
                        Some(near) => format!("Did you mean {near}?"),
                        None => format!("Put the {word} outside the world, as a 2D object"),
                    },
                );
            }
            if let (Some(open), None, false) = (self.open.last_mut(), &name, mask) {
                let result = if word.is_empty() {
                    problem(
                        format!("a line cannot start with {}", c.tokens[0]),
                        "Start with a property, such as opacity 0.5",
                    )
                } else {
                    properties(c, &mut open.object)
                };
                open.bad |= result.is_err();
                // A misspelled object in a group is more likely than a misspelled property.
                if result.is_err()
                    && open.object.kind.holds_objects()
                    && Prop::find(&word, inside).is_none()
                    && let Some(near) = closest(&word, Kind::words(inside))
                {
                    return problem(
                        format!("there is no object or property called {word}"),
                        format!("Did you mean {near}?"),
                    );
                }
                return result.map(|()| None);
            }
            let kinds = Kind::words(inside);
            let found = if word.is_empty() {
                c.raw().map_or("nothing".into(), Token::to_string)
            } else {
                word.clone()
            };
            if Prop::find(&word, inside).is_some() {
                return problem(
                    format!("{word} is a property, but this line belongs to no object"),
                    format!(
                        "Indent it with 2 spaces under the object that should have this {word}"
                    ),
                );
            }
            let fix = match closest(&word, kinds.iter().copied().chain(["let"]).chain(SETTINGS)) {
                Some(near) => format!("Did you mean {near}?"),
                None => format!("Start with one of: {}", kinds.join(", ")),
            };
            return problem(format!("there is no object called {found}"), fix);
        };
        if let Some(open) = self.open.last().filter(|o| !o.object.kind.holds_objects()) {
            let outer = open.object.kind.name();
            return problem(
                format!("a {outer} cannot hold this {word}"),
                format!("Move the {word} to the left, or put both in a group"),
            );
        }
        if self.open.len() >= MAX_DEPTH {
            return problem(
                "the groups are nested too deeply",
                format!("Use at most {MAX_DEPTH} groups inside each other"),
            );
        }
        if mask && self.open.is_empty() {
            return problem(
                "a mask must be inside a group",
                "Add a line group above, and indent the mask and the objects it should cut",
            );
        }
        c.next += 1;
        self.open.push(Open {
            indent,
            body: None,
            object: Object {
                name,
                mask,
                ..blank(kind, number)
            },
            bad: true,
            unknown: false,
        });
        let open = self.open.last_mut().expect("just pushed");
        open.object.content = content(c, kind)?;
        check_content(kind, &open.object.content)?;
        properties(c, &mut open.object)?;
        open.bad = false;
        Ok(None)
    }

    fn let_line(&mut self, c: &mut Cursor) -> Check<(String, Token)> {
        const EXAMPLE: &str = "let headline = \"Fresh Press\"";
        let name = self.new_name(c, EXAMPLE)?;
        if !c.mark('=') {
            return problem(
                format!("let {name} needs ="),
                format!("Write it like this: {EXAMPLE}"),
            );
        }
        if let Some(word) = c.word()
            && !c.lets.contains_key(word)
        {
            return problem(
                format!("let {name} needs a value, but {word} is a word"),
                format!(
                    "Write the word {word} where it is used. A let line holds a text, number, time, size or colour: {EXAMPLE}"
                ),
            );
        }
        let is_value = |t: &Token| {
            if matches!(t, Token::Word(_) | Token::Mark(_)) {
                None
            } else {
                Some(t.clone())
            }
        };
        let value = c.take("a text, number, time, size or colour", EXAMPLE, is_value)?;
        if !c.done() {
            return problem(
                format!("let {name} has more than one value"),
                format!("Write one value: {EXAMPLE}"),
            );
        }
        let Some((_, new)) = self.set.iter().rev().find(|(n, _)| *n == name) else {
            return Ok((name, value));
        };
        if let Token::Text(_) = value {
            return Ok((name, Token::Text(new.clone())));
        }
        let read = lex(new).ok().filter(|t| {
            t.len() == 1 && std::mem::discriminant(&t[0]) == std::mem::discriminant(&value)
        });
        match read {
            Some(mut t) => Ok((name, t.remove(0))),
            None => {
                // Keep the name, so that only this mistake is reported.
                self.errors.push(Error::new(
                    0,
                    format!("{name} cannot be set to {new}"),
                    format!("Use the same kind of value as in the scene, such as {value}"),
                ));
                Ok((name, value))
            }
        }
    }

    fn new_name(&mut self, c: &mut Cursor, example: &str) -> Check<String> {
        let Some(name) = c.word().map(str::to_string) else {
            return problem(
                "a name is missing",
                format!("Write it like this: {example}"),
            );
        };
        if RESERVED.contains(&name.as_str())
            || SETTINGS.contains(&name.as_str())
            || Prop::find(&name, false).is_some()
            || Kind::find(&name, false).is_some()
        {
            return problem(
                format!("{name} is a word of the scene language"),
                format!("Choose another name, such as my-{name}"),
            );
        }
        if self.names.contains(&name) {
            return problem(
                format!("the name {name} is used twice"),
                "Choose another name for one of them",
            );
        }
        self.names.push(name.clone());
        c.next += 1;
        Ok(name)
    }
}

pub(crate) fn blank(kind: Kind, line: usize) -> Object {
    Object {
        kind,
        content: String::new(),
        name: None,
        mask: false,
        set: BTreeMap::new(),
        animate: BTreeMap::new(),
        objects: vec![],
        line,
    }
}

/// Checks the ending of a file, where it decides what the file is.
pub(crate) fn check_content(kind: Kind, content: &str) -> Check<()> {
    let ends = |with: &str| {
        let start = content.len().checked_sub(with.len());
        start
            .is_some_and(|i| content.is_char_boundary(i) && content[i..].eq_ignore_ascii_case(with))
    };
    match kind {
        Kind::Model if !ends(".glb") && !ends(".gltf") => problem(
            format!("{content} is not a model this program can read"),
            "Use a .glb or .gltf file. Blender and most 3D programs can export it",
        ),
        Kind::Sky if content != "studio" && !ends(".hdr") => problem(
            format!("{content} is not a sky this program can read"),
            "Use a .hdr file, or write sky studio",
        ),
        _ => Ok(()),
    }
}

fn content(c: &mut Cursor, kind: Kind) -> Check<String> {
    if kind == Kind::Sky && c.eat(&Token::Word("studio".into())) {
        return Ok("studio".into());
    }
    let (expected, example) = match kind {
        Kind::Text3 => (
            "words in quotes",
            "text \"Fresh Press\" size 0.4 fill #FF5A00",
        ),
        Kind::Model => ("a file name in quotes", "model \"bottle.glb\""),
        Kind::Sky => ("studio or a file name in quotes after sky", "sky studio"),
        Kind::Text => (
            "words in quotes",
            "text \"Fresh Press\" size 96 fill #FF5A00",
        ),
        Kind::Path => (
            "path data in quotes",
            "path \"M0 0L100 50\" stroke #101418 8",
        ),
        Kind::Image | Kind::Image3 => ("a file name in quotes", "image \"photo.jpg\""),
        _ => return Ok(String::new()),
    };
    let word = c.raw().cloned();
    let found = c.take(expected, example, |t| {
        if let Token::Text(t) = t {
            Some(t.clone())
        } else {
            None
        }
    });
    match (found, word) {
        (Err((message, _)), Some(Token::Word(w)))
            if kind != Kind::Sky
                && !c.lets.contains_key(&w)
                && closest(&w, c.lets.keys().map(String::as_str)).is_none() =>
        {
            problem(
                message,
                format!(
                    "Put it in quotes: {} \"{w}\". If {w} is a name of yours, add a line above: let {w} = \"...\"",
                    kind.name()
                ),
            )
        }
        (Ok(text), _) if text.trim().is_empty() => problem(
            format!("this {} is empty", kind.name()),
            format!("Write it like this: {example}"),
        ),
        (found, _) => found,
    }
}

fn properties(c: &mut Cursor, o: &mut Object) -> Check<()> {
    while !c.done() {
        let Some(name) = c.word().map(str::to_string) else {
            let found = c.tokens[c.next].to_string();
            return problem(
                format!("{found} does not belong here"),
                "Each value needs the name of its property before it, such as size 96 or fill #FF5A00",
            );
        };
        let prop = property(&name, o.kind)?;
        c.next += 1;
        let animated = c.mark(':');
        if if animated {
            o.animate.contains_key(&prop)
        } else {
            o.set.contains_key(&prop)
        } {
            return problem(
                format!("this {} already has a {name}", o.kind.name()),
                format!("Keep one {name}"),
            );
        }
        if animated {
            o.animate.insert(prop, c.keys(prop, o.kind)?);
        } else {
            o.set.insert(prop, c.value(prop, o.kind)?);
        }
    }
    Ok(())
}
