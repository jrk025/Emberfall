//! Walking through fresh blood leaves fading red footprints (see
//! "Footprints" in `docs/mechanics/blood.md`). This only tracks when a foot
//! comes down; [`crate::blood`] knows where the blood is and draws them.

use d1_core::math::Vec2;
use d1_render::StainKind;

/// From one step to the next, in pillars.
const STEP: f32 = 0.5;
/// How far each foot is beside the way, in pillars.
const ASIDE: f32 = 0.09;
/// What is left on the soles after a step, and when they count as clean.
const LEFT_OVER: f32 = 0.9;
const CLEAN: f32 = 0.16;
/// Farther than this at once is no walking.
const JUMP: f32 = 1.5;

/// A foot that has just come down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// Where, on the level grid.
    pub at: Vec2,
    /// Which way it points.
    pub angle: f32,
    /// The left foot, not the right one.
    pub left: bool,
    /// What it leaves there, and how much (0 to 1), if it isn't clean.
    pub print: Option<(StainKind, f32)>,
}

/// Somebody who walks.
#[derive(Debug)]
pub struct Walker {
    at: Vec2,
    /// How far they have gone since the last step.
    gone: f32,
    left: bool,
    /// What is on their soles, and how much.
    soles: Option<(StainKind, f32)>,
}

impl Walker {
    /// Somebody with clean soles at `at`.
    pub fn new(at: Vec2) -> Walker {
        Walker {
            at,
            gone: 0.0,
            left: false,
            soles: None,
        }
    }

    /// They are at `at` now. Returns the step they made there, if any.
    pub fn walk_to(&mut self, at: Vec2) -> Option<Step> {
        let way = at - self.at;
        let far = way.length();
        self.at = at;
        if far > JUMP {
            self.gone = 0.0;
            return None;
        }
        self.gone += far;
        if far <= 0.0 || self.gone < STEP {
            return None;
        }
        self.gone = 0.0;
        self.left = !self.left;
        let way = way * (1.0 / far);
        let side = if self.left { -ASIDE } else { ASIDE };
        let print = self.soles;
        self.soles = print
            .map(|(kind, much)| (kind, much * LEFT_OVER))
            .filter(|(_, much)| *much > CLEAN);
        Some(Step {
            at: at + Vec2::new(-way.y, way.x) * side,
            angle: way.y.atan2(way.x),
            left: self.left,
            print,
        })
    }

    /// They have stepped into `kind`, which is `wet` (0 to 1).
    pub fn wade(&mut self, kind: StainKind, wet: f32) {
        if self.soles.is_none_or(|(_, much)| much < wet) {
            self.soles = Some((kind, wet));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_get_weaker_until_the_soles_are_clean() {
        let mut hero = Walker::new(Vec2::new(10.0, 10.0));
        let walk = |hero: &mut Walker, from: i32, to: i32| -> Vec<Step> {
            let places = (from..to).map(|i| Vec2::new(10.0 + i as f32 / 8.0, 10.0));
            places.filter_map(|at| hero.walk_to(at)).collect()
        };
        let clean = walk(&mut hero, 1, 17);
        assert_eq!(clean.len(), 4);
        assert!(clean.iter().all(|s| s.print.is_none()));
        assert!(clean.windows(2).all(|s| s[0].left != s[1].left));
        assert!(clean.iter().all(|s| s.left == (s.at.y < 10.0)));

        hero.wade(StainKind::Blood, 0.9);
        let steps = walk(&mut hero, 17, 200);
        let prints: Vec<f32> = steps.iter().filter_map(|s| Some(s.print?.1)).collect();
        assert!((12..20).contains(&prints.len()), "{}", prints.len());
        assert!(prints.windows(2).all(|p| p[0] > p[1]));
        assert!(steps.last().unwrap().print.is_none());
    }

    #[test]
    fn a_portal_is_no_step() {
        let mut hero = Walker::new(Vec2::new(10.0, 10.0));
        hero.wade(StainKind::Blood, 1.0);
        assert_eq!(hero.walk_to(Vec2::new(60.0, 20.0)), None);
    }
}
