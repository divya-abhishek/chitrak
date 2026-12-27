//! The value of every property at one exact moment.
use chitrak_scene::{Color, Ease, Length, Object, Paint, Prop, Time, Value};

/// A moment in millionths of a second, as an exact fraction, so that 29.97
/// frames per second never drifts.
#[derive(Clone, Copy)]
pub struct Moment {
    top: i128,
    bottom: i128,
}

impl Moment {
    pub fn of_frame(frame: u32, fps: [u32; 2]) -> Moment {
        Moment {
            top: i128::from(frame) * i128::from(fps[1]) * 1_000_000,
            bottom: i128::from(fps[0]),
        }
    }

    pub fn minus(self, t: Time) -> Moment {
        Moment {
            top: self.top - i128::from(t.0) * self.bottom,
            ..self
        }
    }

    pub fn before(self, t: Time) -> bool {
        self.top < i128::from(t.0) * self.bottom
    }

    /// How far this moment is on the way from `a` to `b`, from 0 to 1.
    fn between(self, a: Time, b: Time) -> f64 {
        let (a, b) = (i128::from(a.0) * self.bottom, i128::from(b.0) * self.bottom);
        (self.top - a) as f64 / (b - a) as f64
    }
}

fn ease(ease: Ease, x: f64) -> f64 {
    let (x1, y1, x2, y2) = match ease {
        Ease::Linear => return x,
        Ease::Step => return 0.0,
        Ease::In => (0.32, 0.0, 0.67, 0.0),
        Ease::Out => (0.16, 1.0, 0.3, 1.0),
        Ease::InOut => (0.65, 0.0, 0.35, 1.0),
    };
    let curve = |a: f64, b: f64, t: f64| {
        3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t
    };
    // x only grows along the curve, so halving the range always finds it.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let t = (low + high) / 2.0;
        if curve(x1, x2, t) < x {
            low = t
        } else {
            high = t
        }
    }
    curve(y1, y2, (low + high) / 2.0)
}

/// One object at one moment.
pub struct Look<'a> {
    pub object: &'a Object,
    pub time: Moment,
    pub frame: [f64; 2],
}

impl Look<'_> {
    fn px(&self, l: Length, axis: usize) -> f64 {
        if l.percent {
            l.value / 100.0 * self.frame[axis]
        } else {
            l.value
        }
    }

    /// A value as numbers that can be mixed. Colours are premultiplied, as in CSS.
    fn numbers(&self, p: Prop, v: &Value) -> [f64; 4] {
        match v {
            Value::Number(n) => [*n, 0.0, 0.0, 0.0],
            Value::Length(l) => [
                self.px(
                    *l,
                    usize::from(!matches!(p, Prop::X | Prop::Width | Prop::Wrap)),
                ),
                0.0,
                0.0,
                0.0,
            ],
            Value::Pair([a, b]) | Value::Dims([a, b]) => [self.px(*a, 0), self.px(*b, 1), 0.0, 0.0],
            Value::Paint(Paint::Solid(Color(c))) => {
                let [r, g, b, a] = c.map(|c| f64::from(c) / 255.0);
                [r * a, g * a, b * a, a]
            }
            _ => [0.0; 4],
        }
    }

    pub fn get(&self, p: Prop) -> Option<[f64; 4]> {
        let Some(keys) = self.object.animate.get(&p) else {
            return self.object.set.get(&p).map(|v| self.numbers(p, v));
        };
        let i = keys.partition_point(|k| !self.time.before(k.time));
        if i == 0 || i == keys.len() {
            return keys
                .get(i.saturating_sub(1))
                .map(|k| self.numbers(p, &k.value));
        }
        let (from, to) = (&keys[i - 1], &keys[i]);
        let part = ease(to.ease, self.time.between(from.time, to.time));
        let (a, b) = (self.numbers(p, &from.value), self.numbers(p, &to.value));
        Some(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part))
    }

    pub fn number(&self, p: Prop, default: f64) -> f64 {
        self.get(p).map_or(default, |v| v[0])
    }

    pub fn word(&self, p: Prop) -> Option<&'static str> {
        match self.object.set.get(&p) {
            Some(Value::Word(w)) => Some(w),
            _ => None,
        }
    }

    pub fn at(&self) -> [f64; 2] {
        let at = self.get(Prop::At).unwrap_or_default();
        [self.number(Prop::X, at[0]), self.number(Prop::Y, at[1])]
    }

    /// Width and height, where only one of them may be known.
    pub fn sides(&self) -> [Option<f64>; 2] {
        let size = self.get(Prop::Size);
        [
            self.get(Prop::Width).map(|w| w[0]).or(size.map(|s| s[0])),
            self.get(Prop::Height).map(|h| h[0]).or(size.map(|s| s[1])),
        ]
    }
}
