//! Timing curves (CSS cubic-bezier) and tweens that can be retargeted midway,
//! the way CSS transitions start over from wherever they are.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezier {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Bezier {
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Bezier { x1, y1, x2, y2 }
    }
    pub const LINEAR: Bezier = Bezier::new(0.0, 0.0, 1.0, 1.0);
    /// CSS `ease-out`.
    pub const EASE_OUT: Bezier = Bezier::new(0.0, 0.0, 0.58, 1.0);
    /// Fast start, long settle: things arriving.
    pub const ARRIVE: Bezier = Bezier::new(0.16, 1.0, 0.3, 1.0);
    /// Slow start, quick finish: things leaving.
    pub const LEAVE: Bezier = Bezier::new(0.7, 0.0, 0.84, 0.0);
    /// Overshoots and settles: a number popping in.
    pub const POP: Bezier = Bezier::new(0.2, 1.6, 0.4, 1.0);

    fn sample(a: f64, b: f64, s: f64) -> f64 {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    }

    fn slope(a: f64, b: f64, s: f64) -> f64 {
        let u = 1.0 - s;
        3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
    }

    /// Progress (0..1) at time fraction `t` (0..1).
    pub fn ease(&self, t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        if *self == Bezier::LINEAR {
            return t;
        }
        // Solve x(s) = t: Newton's method, then bisection if it didn't converge.
        let mut s = t;
        for _ in 0..8 {
            let x = Self::sample(self.x1, self.x2, s) - t;
            if x.abs() < 1e-7 {
                return Self::sample(self.y1, self.y2, s);
            }
            let d = Self::slope(self.x1, self.x2, s);
            if d.abs() < 1e-6 {
                break;
            }
            s -= x / d;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        s = t;
        for _ in 0..40 {
            let x = Self::sample(self.x1, self.x2, s);
            if (x - t).abs() < 1e-7 {
                break;
            }
            if x < t {
                lo = s;
            } else {
                hi = s;
            }
            s = (lo + hi) / 2.0;
        }
        Self::sample(self.y1, self.y2, s)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f64,
    to: f64,
    start: f64,
    delay: f64,
    dur: f64,
    curve: Bezier,
}

impl Tween {
    pub fn at(v: f64) -> Tween {
        Tween { from: v, to: v, start: 0.0, delay: 0.0, dur: 0.0, curve: Bezier::LINEAR }
    }

    pub fn value(&self, now: f64) -> f64 {
        if self.dur <= 0.0 {
            return if now >= self.start + self.delay { self.to } else { self.from };
        }
        let t = ((now - self.start - self.delay) / self.dur).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * self.curve.ease(t)
    }

    pub fn target(&self) -> f64 {
        self.to
    }

    /// Head for `to`, starting from wherever the tween is now.
    pub fn go(&mut self, to: f64, now: f64, dur: f64, delay: f64, curve: Bezier) {
        if (to - self.to).abs() < 1e-9 {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
        self.delay = delay;
        self.dur = dur;
        self.curve = curve;
    }

    /// Jump straight to a value.
    pub fn set(&mut self, v: f64) {
        *self = Tween::at(v);
    }

    pub fn moving(&self, now: f64) -> bool {
        now < self.start + self.delay + self.dur && (self.to - self.from).abs() > 1e-9
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_and_tweens() {
        assert!((Bezier::LINEAR.ease(0.3) - 0.3).abs() < 1e-9);
        // ARRIVE is mostly there early on; LEAVE has barely started.
        assert!(Bezier::ARRIVE.ease(0.25) > 0.8);
        assert!(Bezier::LEAVE.ease(0.25) < 0.05);
        // POP overshoots past 1 before settling.
        assert!((0..100).map(|i| Bezier::POP.ease(i as f64 / 100.0)).fold(0.0, f64::max) > 1.05);
        let mut t = Tween::at(0.0);
        t.go(1.0, 10.0, 1.0, 0.0, Bezier::LINEAR);
        assert!((t.value(10.5) - 0.5).abs() < 1e-9);
        t.go(0.0, 10.5, 1.0, 0.0, Bezier::LINEAR); // reverse midway: from 0.5
        assert!((t.value(10.5) - 0.5).abs() < 1e-9);
        assert!((t.value(11.0) - 0.25).abs() < 1e-9);
        assert!(t.moving(11.2) && !t.moving(11.6));
        let mut d = Tween::at(1.0);
        d.go(0.0, 0.0, 0.2, 0.35, Bezier::LINEAR);
        assert_eq!(d.value(0.3), 1.0, "holds during the delay");
        assert_eq!(d.value(0.6), 0.0);
    }
}
