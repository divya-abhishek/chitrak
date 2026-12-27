//! The value of every property at one exact moment.
use chitrak_scene::{Color, Length, Moment, Object, Paint, Prop, Value, ease};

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
