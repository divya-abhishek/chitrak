//! The world of a scene with its files loaded, and where everything is at a moment.
use std::collections::{BTreeMap, HashMap};

use chitrak_model::{Matrix, Model, Pose};
use chitrak_scene::{Color, Ease, Error, Kind, Moment, Object, Paint, Prop, Scene, Value, ease};

use crate::sky::Sky;
use crate::space::{self, Bounds, V3, add, corners, grow, middle, mul, sub};
use crate::{Problem, Tone};

/// Unpacked pictures and models of one scene may use 2 GB.
const ROOM: u64 = 2 << 30;
pub const MAX_LIGHTS: usize = 32;
/// Half the longer side of the film, in millimetres.
const HALF_FILM: f64 = 18.0;

pub struct Loaded {
    pub model: Model,
    /// The pictures of the model, unpacked: red, green, blue, opacity.
    pub images: Vec<([u32; 2], Vec<u8>)>,
}

/// Everything 3D in a scene, with its files, ready for a GPU.
pub struct Stage {
    pub(crate) world: Object,
    pub(crate) models: BTreeMap<String, Loaded>,
    pub(crate) sky: Option<Sky>,
    fps: [u32; 2],
    /// Width and height of the picture.
    size: [u32; 2],
    /// Size and place of each model without its animation running, by line order of the objects.
    boxes: HashMap<usize, Bounds>,
    whole: Bounds,
    notes: Vec<String>,
}

/// What a thing is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape<'a> {
    Box,
    Sphere,
    Ground,
    Model(&'a str),
}

pub struct Thing<'a> {
    /// Its number among all objects, the same in every frame.
    pub id: usize,
    pub shape: Shape<'a>,
    /// From the model, or from a shape of size 1, to the world.
    pub matrix: Matrix,
    pub pose: Option<Pose>,
    /// Linear colour and opacity, for shapes.
    pub color: [f32; 4],
    pub rough: f32,
    pub metal: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lamp {
    /// Its width in radians.
    Sun(f64),
    Point,
    /// Cosine of half the cone, and how soft it ends.
    Spot(f64, f64),
    /// Width and height.
    Area([f64; 2]),
}

pub struct Light {
    pub id: usize,
    pub lamp: Lamp,
    /// The place, and for a sun the direction towards it.
    pub at: V3,
    pub forward: V3,
    /// Radius of round lamps.
    pub radius: f64,
    /// Watts per steradian straight ahead, for a sun watts per square metre.
    pub power: [f64; 3],
}

pub struct Camera {
    pub at: V3,
    /// Right, up and back.
    pub axes: [V3; 3],
    /// How far a point at distance 1 (without perspective: at any distance) may
    /// be from the middle to be seen.
    pub half: [f64; 2],
    pub flat: bool,
    pub lens_radius: f64,
    pub focus: f64,
    pub exposure: f64,
    pub tone: Tone,
}

pub struct Shot<'a> {
    pub things: Vec<Thing<'a>>,
    pub lights: Vec<Light>,
    pub camera: Camera,
    pub sky_power: f64,
    /// In degrees.
    pub sky_turn: f64,
    pub sky_seen: bool,
}

/// A moment of a frame, and the moment while the shutter is open.
#[derive(Clone, Copy)]
struct Now {
    frame: Moment,
    sub: Moment,
}

fn linear(c: f64) -> f32 {
    (if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }) as f32
}

/// Values as numbers that can be mixed. Colours are premultiplied, as in 2D.
fn numbers(v: &Value) -> [f64; 4] {
    match v {
        Value::Number(n) => [*n, 0.0, 0.0, 0.0],
        Value::Place([x, y, z]) | Value::Solid([x, y, z]) => [*x, *y, *z, 0.0],
        Value::Dims([a, b]) => [a.value, b.value, 0.0, 0.0],
        Value::Paint(Paint::Solid(Color(c))) => {
            let [r, g, b, a] = c.map(|c| f64::from(c) / 255.0);
            [r * a, g * a, b * a, a]
        }
        _ => [0.0; 4],
    }
}

fn value(o: &Object, p: Prop, now: Now, numbers: &dyn Fn(&Value) -> [f64; 4]) -> Option<[f64; 4]> {
    let Some(keys) = o.animate.get(&p) else {
        return o.set.get(&p).map(numbers);
    };
    // A jump happens between two frames, so it never blurs.
    let jumps = keys.iter().enumerate().any(|(i, k)| {
        let sudden = i > 0 && (k.ease == Ease::Step || keys[i - 1].time == k.time);
        sudden && now.frame.before(k.time) != now.sub.before(k.time)
    });
    let time = if jumps { now.frame } else { now.sub };
    let i = keys.partition_point(|k| !time.before(k.time));
    if i == 0 || i == keys.len() {
        return keys.get(i.saturating_sub(1)).map(|k| numbers(&k.value));
    }
    let (from, to) = (&keys[i - 1], &keys[i]);
    let part = ease(to.ease, time.between(from.time, to.time));
    let (a, b) = (numbers(&from.value), numbers(&to.value));
    Some(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part))
}

/// One object at a moment.
struct Look<'a> {
    o: &'a Object,
    now: Now,
}

impl Look<'_> {
    fn get(&self, p: Prop) -> Option<[f64; 4]> {
        value(self.o, p, self.now, &numbers)
    }

    fn number(&self, p: Prop, or: f64) -> f64 {
        self.get(p).map_or(or, |v| v[0])
    }

    fn three(&self, p: Prop, or: V3) -> V3 {
        self.get(p).map_or(or, |[x, y, z, _]| [x, y, z])
    }

    fn at(&self) -> V3 {
        let at = self.three(Prop::At, [0.0; 3]);
        [
            self.number(Prop::X, at[0]),
            self.number(Prop::Y, at[1]),
            self.number(Prop::Z, at[2]),
        ]
    }

    fn word(&self, p: Prop) -> Option<&'static str> {
        match self.o.set.get(&p) {
            Some(Value::Word(w)) => Some(w),
            _ => None,
        }
    }

    /// Linear colour and opacity.
    fn fill(&self, or: f64) -> [f32; 4] {
        let [r, g, b, a] = self.get(Prop::Fill).unwrap_or([or, or, or, 1.0]);
        let one = |c: f64| linear(if a > 0.0 { c / a } else { 0.0 });
        [one(r), one(g), one(b), a as f32]
    }
}

/// One object that is shown at a moment, and what holds it.
struct Seen<'a> {
    id: usize,
    look: Look<'a>,
    parent: Matrix,
}

fn direction(m: &Matrix, v: V3) -> V3 {
    sub(m.point(v), m.point([0.0; 3]))
}

fn all_kinds(objects: &[Object], found: &mut Vec<Kind>) {
    for o in objects {
        found.push(o.kind);
        all_kinds(&o.objects, found);
    }
}

impl Stage {
    /// Loads the models and the sky. `None` when the scene has no 3D.
    pub fn load(
        scene: &Scene,
        load: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Option<Stage>, Vec<Error>> {
        let Some(world) = scene.objects.iter().find(|o| o.kind == Kind::World) else {
            return Ok(None);
        };
        let mut stage = Stage {
            world: world.clone(),
            models: BTreeMap::new(),
            sky: None,
            fps: scene.fps,
            size: scene.size,
            boxes: HashMap::new(),
            whole: [[-0.5; 3], [0.5; 3]],
            notes: vec![],
        };
        let mut errors = vec![];
        let mut room = ROOM;
        stage.files(&world.objects, load, &mut room, &mut errors);

        let mut kinds = vec![];
        all_kinds(&world.objects, &mut kinds);
        let light = |k: &&Kind| matches!(k, Kind::Sun | Kind::Area | Kind::Point | Kind::Spot);
        let lights = kinds.iter().filter(light).count();
        if lights > MAX_LIGHTS {
            errors.push(Error::new(
                world.line,
                format!("the world has {lights} lights"),
                format!("Use at most {MAX_LIGHTS} lights"),
            ));
        }
        if lights == 0 && !kinds.contains(&Kind::Sky) {
            stage.sky = Some(Sky::studio());
        }
        if !errors.is_empty() {
            errors.sort_by_key(|e| e.line);
            return Err(errors);
        }
        stage.measure(scene);
        Ok(Some(stage))
    }

    /// What the files ask for that is not drawn.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Every thing with a surface, whenever it is shown.
    pub(crate) fn shapes(&self) -> Vec<Shape<'_>> {
        fn walk<'a>(objects: &'a [Object], out: &mut Vec<Shape<'a>>) {
            for o in objects {
                match o.kind {
                    Kind::Box3 => out.push(Shape::Box),
                    Kind::Sphere => out.push(Shape::Sphere),
                    Kind::Ground => out.push(Shape::Ground),
                    Kind::Model => out.push(Shape::Model(&o.content)),
                    _ => walk(&o.objects, out),
                }
            }
        }
        let mut out = vec![];
        walk(&self.world.objects, &mut out);
        out
    }

    /// The most shadow pictures that one moment can need.
    pub(crate) fn shadows(&self) -> usize {
        let mut kinds = vec![];
        all_kinds(&self.world.objects, &mut kinds);
        let need = kinds.iter().map(|k| match k {
            Kind::Sun => 1,
            Kind::Area | Kind::Point | Kind::Spot => 6,
            _ => 0,
        });
        need.sum()
    }

    fn files(
        &mut self,
        objects: &[Object],
        load: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        room: &mut u64,
        errors: &mut Vec<Error>,
    ) {
        for o in objects {
            self.files(&o.objects, load, room, errors);
            let name = &o.content;
            let read = |name: &str| {
                load(name).map_err(|e| {
                    (
                        format!("cannot be opened: {e}"),
                        "Check the name of the file".to_string(),
                    )
                })
            };
            let done: Result<(), Problem> = match o.kind {
                Kind::Text3 | Kind::Image3 => {
                    errors.push(Error::new(
                        o.line,
                        format!("{} inside a world cannot be drawn yet", o.kind.name()),
                        "Put it outside the world, where it is drawn flat over the 3D picture",
                    ));
                    continue;
                }
                Kind::Sky if name == "studio" => {
                    self.sky = Some(Sky::studio());
                    Ok(())
                }
                Kind::Sky => read(name)
                    .and_then(|data| Sky::read(&data, room))
                    .map(|sky| self.sky = Some(sky)),
                Kind::Model => self.model(o, &read, load, room),
                _ => Ok(()),
            };
            if let Err((message, fix)) = done {
                errors.push(Error::new(o.line, format!("{name} {message}"), fix));
            }
        }
    }

    fn model(
        &mut self,
        o: &Object,
        read: &dyn Fn(&str) -> Result<Vec<u8>, Problem>,
        load: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        room: &mut u64,
    ) -> Result<(), Problem> {
        let name = &o.content;
        if !self.models.contains_key(name) {
            let folder = name.rfind(['/', '\\']).map_or("", |i| &name[..=i]);
            let beside = |file: &str| load(&format!("{folder}{file}"));
            let model = Model::new(&read(name)?, &beside, room)?;
            let mut images = vec![];
            for (i, image) in model.images.iter().enumerate() {
                let unpacked = chitrak_draw::pixels(image, room).map_err(|(what, fix)| {
                    (format!("has a picture (number {}) that {what}", i + 1), fix)
                })?;
                images.push(unpacked);
            }
            if !model.missing.is_empty() {
                self.notes.push(format!(
                    "{name} asks for {}, which is not drawn yet.",
                    model.missing.join(", ")
                ));
            }
            self.models.insert(name.clone(), Loaded { model, images });
        }
        if let Some(Value::Clip(clip)) = o.set.get(&Prop::Clip) {
            self.models[name].model.clip(clip)?;
        }
        Ok(())
    }

    /// Finds how large everything is, for `fit`, `anchor`, `look` and a camera of its own.
    fn measure(&mut self, scene: &Scene) {
        fn walk(
            stage: &Stage,
            objects: &[Object],
            id: &mut usize,
            out: &mut HashMap<usize, Bounds>,
        ) {
            for o in objects {
                let own = *id;
                *id += 1;
                if let (Kind::Model, Some(loaded)) = (o.kind, stage.models.get(&o.content)) {
                    let pose = loaded.model.pose(clip(o, &loaded.model), 0.0);
                    if let Some(bounds) = loaded.model.bounds(&pose) {
                        out.insert(own, bounds);
                    }
                }
                walk(stage, &o.objects, id, out);
            }
        }
        let mut boxes = HashMap::new();
        walk(self, &self.world.objects, &mut 0, &mut boxes);
        self.boxes = boxes;

        // Eight moments show where things go, for a camera that chooses its own place.
        let length = scene.length.0 as f64 / 1e6;
        let (mut things, mut floor) = (None, None);
        for i in 0..8 {
            let time = Moment::of_frame(0, self.fps).plus(length * f64::from(i) / 8.0);
            let now = Now {
                frame: time,
                sub: time,
            };
            let mut seen = vec![];
            self.walk(&self.world.objects, now, Matrix::ONE, &mut 0, &mut seen);
            for s in &seen {
                let into = if s.look.o.kind == Kind::Ground {
                    &mut floor
                } else {
                    &mut things
                };
                if let Some((matrix, bounds)) = self.place(s) {
                    corners(bounds).for_each(|c| grow(into, matrix.point(c)));
                }
            }
        }
        if let Some(found) = things.or(floor) {
            self.whole = found;
        }
    }

    /// Every object that is shown at a moment.
    fn walk<'a>(
        &self,
        objects: &'a [Object],
        now: Now,
        parent: Matrix,
        id: &mut usize,
        seen: &mut Vec<Seen<'a>>,
    ) {
        for o in objects {
            let own = *id;
            *id += 1;
            let time = |p| match o.set.get(&p) {
                Some(Value::Time(t)) => Some(*t),
                _ => None,
            };
            let (start, end) = (time(Prop::Start), time(Prop::End));
            if start.is_some_and(|t| now.frame.before(t))
                || end.is_some_and(|t| !now.frame.before(t))
            {
                skip(&o.objects, id);
                continue;
            }
            let now = start.map_or(now, |t| Now {
                frame: now.frame.minus(t),
                sub: now.sub.minus(t),
            });
            let look = Look { o, now };
            if o.kind == Kind::Group3 {
                let inside = parent.times(&turned(&look, [look.number(Prop::Scale, 1.0); 3]));
                seen.push(Seen {
                    id: own,
                    look,
                    parent,
                });
                self.walk(&o.objects, now, inside, id, seen);
            } else {
                seen.push(Seen {
                    id: own,
                    look,
                    parent,
                });
            }
        }
    }

    /// From the thing's own shape to the world, and how large the shape is.
    fn place(&self, s: &Seen) -> Option<(Matrix, Bounds)> {
        let look = &s.look;
        let scale = look.number(Prop::Scale, 1.0);
        let bottom = look.word(Prop::Anchor) == Some("bottom");
        let unit = [[-0.5; 3], [0.5; 3]];
        let (matrix, bounds) = match look.o.kind {
            Kind::Box3 | Kind::Sphere => {
                let size = look.three(Prop::Size, [1.0; 3]);
                let up = space::moved([0.0, if bottom { 0.5 } else { 0.0 }, 0.0]);
                (turned(look, mul(size, scale)).times(&up), unit)
            }
            Kind::Ground => {
                let [w, d, ..] = look.get(Prop::Size).unwrap_or([60.0, 60.0, 0.0, 0.0]);
                let flat = [[-0.5, 0.0, -0.5], [0.5, 0.0, 0.5]];
                (turned(look, mul([w, 1.0, d], scale)), flat)
            }
            Kind::Model => {
                let bounds = *self.boxes.get(&s.id)?;
                let size = sub(bounds[1], bounds[0]);
                let longest = size.into_iter().fold(1e-9, f64::max);
                let scale = look.get(Prop::Fit).map_or(scale, |f| f[0] / longest);
                let [x, y, z] = middle(bounds);
                let by = match look.word(Prop::Anchor) {
                    Some("bottom") => [-x, -bounds[0][1], -z],
                    Some(_) => [-x, -y, -z],
                    None => [0.0; 3],
                };
                (turned(look, [scale; 3]).times(&space::moved(by)), bounds)
            }
            _ => return None,
        };
        Some((s.parent.times(&matrix), bounds))
    }

    /// Everything while the shutter is open, `aside` of the way (-0.5 to 0.5) from the middle.
    pub fn shot(&self, frame: u32, aside: f64) -> Shot<'_> {
        let time = Moment::of_frame(frame, self.fps);
        let camera = self.world.objects.iter().find(|o| o.kind == Kind::Camera);
        // A camera may also be in a group.
        fn inside(objects: &[Object]) -> Option<&Object> {
            objects.iter().find_map(|o| {
                if o.kind == Kind::Camera {
                    Some(o)
                } else {
                    inside(&o.objects)
                }
            })
        }
        let camera = camera.or_else(|| inside(&self.world.objects));
        let open = match camera.and_then(|c| c.set.get(&Prop::Shutter)) {
            Some(Value::Number(n)) => *n,
            _ => 0.5,
        };
        let sub = time.plus(aside * open * f64::from(self.fps[1]) / f64::from(self.fps[0]));
        let mut now = Now { frame: time, sub };
        if let Some(Value::Time(start)) = self.world.set.get(&Prop::Start) {
            now = Now {
                frame: time.minus(*start),
                sub: sub.minus(*start),
            };
        }
        let mut seen = vec![];
        self.walk(&self.world.objects, now, Matrix::ONE, &mut 0, &mut seen);

        // Where `look` and `focus` find an object: the middle of it.
        let mut middles: HashMap<&str, V3> = HashMap::new();
        for s in &seen {
            let Some(name) = s.look.o.name.as_deref() else {
                continue;
            };
            let own = |s: &Seen| self.place(s).map(|(m, b)| m.point(middle(b)));
            let at = own(s).or_else(|| {
                // The middle of everything in a group, or simply its place.
                let last = s.id + count(&s.look.o.objects);
                let mut all = None;
                for child in seen.iter().filter(|c| c.id > s.id && c.id <= last) {
                    if let Some((m, b)) = self.place(child) {
                        corners(b).for_each(|c| grow(&mut all, m.point(c)));
                    }
                }
                all.map(middle)
            });
            middles.insert(name, at.unwrap_or_else(|| s.parent.point(s.look.at())));
        }
        // A place is in the group of the object, a name is anywhere.
        let target = |s: &Seen, p: Prop| {
            let found = |v: &Value| {
                let v = match v {
                    Value::Name(n) => middles.get(n.as_str()).copied().unwrap_or([0.0; 3]),
                    v => {
                        let [x, y, z, _] = numbers(v);
                        s.parent.point([x, y, z])
                    }
                };
                [v[0], v[1], v[2], 0.0]
            };
            value(s.look.o, p, s.look.now, &found).map(|[x, y, z, _]| [x, y, z])
        };

        let mut shot = Shot {
            things: vec![],
            lights: vec![],
            camera: self.camera(
                seen.iter().find(|s| s.look.o.kind == Kind::Camera),
                &target,
                &middles,
            ),
            sky_power: 1.0,
            sky_turn: 0.0,
            sky_seen: false,
        };
        for s in &seen {
            let look = &s.look;
            let shape = match look.o.kind {
                Kind::Box3 => Shape::Box,
                Kind::Sphere => Shape::Sphere,
                Kind::Ground => Shape::Ground,
                Kind::Model => Shape::Model(&look.o.content),
                Kind::Sky => {
                    shot.sky_power = look.number(Prop::Power, 1.0);
                    shot.sky_turn = look.number(Prop::Turn, 0.0);
                    shot.sky_seen = look.word(Prop::Show) == Some("yes");
                    continue;
                }
                Kind::Sun | Kind::Area | Kind::Point | Kind::Spot => {
                    shot.lights.push(light(s, target(s, Prop::Look)));
                    continue;
                }
                _ => continue,
            };
            let Some((matrix, _)) = self.place(s) else {
                continue;
            };
            let pose = self
                .models
                .get(&look.o.content)
                .filter(|_| look.o.kind == Kind::Model)
                .map(|l| {
                    l.model
                        .pose(clip(look.o, &l.model), look.now.sub.seconds().max(0.0))
                });
            shot.things.push(Thing {
                id: s.id,
                shape,
                matrix,
                pose,
                color: look.fill(0.8),
                rough: look.number(Prop::Rough, 0.6) as f32,
                metal: look.number(Prop::Metal, 0.0) as f32,
            });
        }
        shot
    }

    fn camera(
        &self,
        seen: Option<&Seen>,
        target: &dyn Fn(&Seen, Prop) -> Option<V3>,
        middles: &HashMap<&str, V3>,
    ) -> Camera {
        let number = |p, or| seen.map_or(or, |s| s.look.number(p, or));
        let [w, h] = self.size.map(f64::from);
        let ortho = seen.and_then(|s| s.look.get(Prop::Ortho)).map(|v| v[0]);
        let lens = number(Prop::Lens, 50.0);
        let half = match ortho {
            Some(tall) => [tall / 2.0 * w / h, tall / 2.0],
            None => [w, h].map(|side| HALF_FILM / lens * side / w.max(h)),
        };
        let aim = seen
            .and_then(|s| target(s, Prop::Look))
            .unwrap_or_else(|| middle(self.whole));
        let placed = |p| {
            seen.is_some_and(|s| s.look.o.set.contains_key(&p) || s.look.o.animate.contains_key(&p))
        };
        let at = if [Prop::At, Prop::X, Prop::Y, Prop::Z]
            .into_iter()
            .any(placed)
        {
            seen.map_or([0.0; 3], |s| s.parent.point(s.look.at()))
        } else {
            self.overview(aim, half, ortho.is_some())
        };
        let axes = space::facing(sub(aim, at));
        let away = |p: V3| space::dot(sub(at, p), axes[2]);
        let focus = seen.and_then(|s| {
            let found = |v: &Value| match v {
                Value::Number(n) => [*n, 0.0, 0.0, 0.0],
                Value::Name(n) => [
                    away(middles.get(n.as_str()).copied().unwrap_or(aim)),
                    0.0,
                    0.0,
                    0.0,
                ],
                v => {
                    let [x, y, z, _] = numbers(v);
                    [away(s.parent.point([x, y, z])), 0.0, 0.0, 0.0]
                }
            };
            value(s.look.o, Prop::Focus, s.look.now, &found).map(|v| v[0])
        });
        let fstop = number(Prop::Fstop, 0.0);
        Camera {
            at,
            axes,
            half,
            flat: ortho.is_some(),
            lens_radius: if fstop > 0.0 {
                lens / 1000.0 / (2.0 * fstop)
            } else {
                0.0
            },
            focus: focus.unwrap_or_else(|| space::long(sub(aim, at))).max(1e-3),
            exposure: number(Prop::Exposure, 1.0),
            tone: match seen.and_then(|s| s.look.word(Prop::Tone)) {
                Some("neutral") => Tone::Neutral,
                Some("none") => Tone::None,
                _ => Tone::Agx,
            },
        }
    }

    /// The nearest place, a little above the front, that sees the whole world.
    fn overview(&self, aim: V3, half: [f64; 2], flat: bool) -> V3 {
        let (s, c) = 12f64.to_radians().sin_cos();
        let back = [0.0, s, c];
        let size = space::long(sub(self.whole[1], self.whole[0])).max(1e-3);
        if flat {
            return add(aim, mul(back, size * 2.0 + 1.0));
        }
        let [right, up, _] = space::facing(mul(back, -1.0));
        let sees = |far: f64| {
            corners(self.whole).all(|p| {
                let p = sub(p, add(aim, mul(back, far)));
                let depth = -space::dot(p, back);
                let fits = |axis, half: f64| space::dot(p, axis).abs() <= half * depth * 0.88;
                depth > 0.0 && fits(right, half[0]) && fits(up, half[1])
            })
        };
        let (mut low, mut high) = (0.0, size);
        while !sees(high) && high < 1e9 {
            high *= 2.0;
        }
        for _ in 0..50 {
            let far = (low + high) / 2.0;
            if sees(far) { high = far } else { low = far }
        }
        add(aim, mul(back, high))
    }
}

fn light(s: &Seen, aim: Option<V3>) -> Light {
    use std::f64::consts::PI;
    let look = &s.look;
    let [r, g, b, _] = look.fill(1.0).map(f64::from);
    let power = look.number(
        Prop::Power,
        if look.o.kind == Kind::Sun { 3.0 } else { 100.0 },
    );
    let at = s.parent.point(look.at());
    let size = look.get(Prop::Size);
    let round = size.map_or(0.1, |v| v[0]);
    let mut out = Light {
        id: s.id,
        lamp: Lamp::Point,
        at,
        forward: space::unit(sub(aim.unwrap_or([0.0; 3]), at), [0.0, -1.0, 0.0]),
        radius: round / 2.0,
        power: [r, g, b],
    };
    let strength = match look.o.kind {
        Kind::Sun => {
            let (es, ec) = look.number(Prop::Elevation, 45.0).to_radians().sin_cos();
            let (azs, azc) = look.number(Prop::Azimuth, 0.0).to_radians().sin_cos();
            let towards = direction(&s.parent, [azs * ec, es, azc * ec]);
            out.at = space::unit(towards, [0.0, 1.0, 0.0]);
            out.forward = mul(out.at, -1.0);
            out.lamp = Lamp::Sun(size.map_or(0.5, |v| v[0]).to_radians());
            power
        }
        Kind::Area => {
            let [w, h, ..] = size.unwrap_or([1.0, 1.0, 0.0, 0.0]);
            out.lamp = Lamp::Area([w, h]);
            power / PI
        }
        Kind::Spot => {
            let half = look.number(Prop::Cone, 45.0).to_radians() / 2.0;
            out.lamp = Lamp::Spot(half.cos(), look.number(Prop::Soft, 0.15));
            power / (4.0 * PI)
        }
        _ => power / (4.0 * PI),
    };
    out.power = out.power.map(|c| c * strength);
    out
}

fn clip(o: &Object, model: &Model) -> Option<usize> {
    match o.set.get(&Prop::Clip) {
        Some(Value::Clip(name)) => model.clip(name).ok(),
        Some(_) => None,
        None => (!model.clips.is_empty()).then_some(0),
    }
}

fn turned(look: &Look, scale: V3) -> Matrix {
    space::placed(
        look.at(),
        look.number(Prop::Turn, 0.0),
        look.number(Prop::Tilt, 0.0),
        look.number(Prop::Roll, 0.0),
        scale,
    )
}

fn count(objects: &[Object]) -> usize {
    objects.iter().map(|o| 1 + count(&o.objects)).sum()
}

fn skip(objects: &[Object], id: &mut usize) {
    *id += count(objects);
}
