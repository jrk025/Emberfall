//! Small animations of panels and menus. They only change how things look;
//! input never waits for them. With animations off, callers pass a huge
//! time step, so everything jumps into place.

/// A value that eases toward its target, fast at first and then slower.
/// It jumps straight to the first target it gets.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Glide(Option<f32>);

impl Glide {
    /// Moves toward `to` for `seconds`; a higher `pace` gets there faster.
    pub fn toward(&mut self, to: f32, pace: f32, seconds: f32) {
        let at = self.0.unwrap_or(to);
        let left = (to - at) * (-pace * seconds).exp();
        self.0 = Some(if left.abs() < 0.05 { to } else { to - left });
    }

    /// Where it is now.
    pub fn at(&self) -> f32 {
        self.0.unwrap_or_default()
    }
}

/// A fade in and out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fade(f32);

impl Fade {
    /// Something that is there from the beginning.
    pub fn full() -> Fade {
        Fade(1.0)
    }

    /// Fades in (if `on`) or out for `seconds`; a full fade takes `whole`
    /// seconds.
    pub fn step(&mut self, on: bool, whole: f32, seconds: f32) {
        let by = seconds / whole;
        self.0 = (self.0 + if on { by } else { -by }).clamp(0.0, 1.0);
    }

    /// How visible it is, from 0 to 1, eased at both ends.
    pub fn shown(&self) -> f32 {
        self.0 * self.0 * (3.0 - 2.0 * self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_glide_and_arrive() {
        let mut g = Glide::default();
        g.toward(10.0, 8.0, 0.01);
        assert_eq!(g.at(), 10.0, "the first place at once");
        let mut before = 10.0;
        for _ in 0..200 {
            g.toward(50.0, 8.0, 0.01);
            assert!(g.at() >= before && g.at() <= 50.0);
            before = g.at();
        }
        assert_eq!(g.at(), 50.0);
        g.toward(0.0, 8.0, f32::INFINITY);
        assert_eq!(g.at(), 0.0, "without animations");
        g.toward(0.0, 8.0, f32::INFINITY);
        assert_eq!(g.at(), 0.0);
    }

    #[test]
    fn things_fade_in_and_out() {
        let mut f = Fade::default();
        f.step(true, 0.2, 0.1);
        assert!((f.shown() - 0.5).abs() < 0.001);
        f.step(true, 0.2, 0.3);
        assert_eq!(f.shown(), 1.0);
        f.step(false, 0.2, f32::INFINITY);
        assert_eq!(f.shown(), 0.0);
    }
}
