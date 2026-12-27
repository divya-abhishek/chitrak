//! Exact moments, and how animated values move between them.
use crate::{Ease, Time};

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

    /// A little later or earlier, for the time a shutter is open.
    pub fn plus(self, seconds: f64) -> Moment {
        Moment {
            top: self.top + (seconds * 1e6 * self.bottom as f64).round() as i128,
            ..self
        }
    }

    pub fn seconds(self) -> f64 {
        self.top as f64 / self.bottom as f64 / 1e6
    }

    pub fn before(self, t: Time) -> bool {
        self.top < i128::from(t.0) * self.bottom
    }

    /// How far this moment is on the way from `a` to `b`, from 0 to 1.
    pub fn between(self, a: Time, b: Time) -> f64 {
        let (a, b) = (i128::from(a.0) * self.bottom, i128::from(b.0) * self.bottom);
        (self.top - a) as f64 / (b - a) as f64
    }
}

/// How far a move is when `x` of its time has passed.
pub fn ease(ease: Ease, x: f64) -> f64 {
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
