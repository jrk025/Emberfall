//! The light of a bolt or a flame doesn't go out at once when it is gone: it
//! fades for a moment where it was. Only in the smooth light, and only drawn;
//! the rules of the game never ask about it.

use d1_core::light_field::Light;
use d1_core::world::Area;

/// For how many ticks a light fades after what gave it is gone.
const FADE_TICKS: f64 = 10.0;
/// Farther than this many pillars from where a light was, a light of the same
/// look is another one.
const SAME_LIGHT: f32 = 2.5;
/// No more fading lights than this at once (a lightning bolt leaves many).
const MOST: usize = 48;

/// The lights of the last frame, and those fading.
#[derive(Debug, Default)]
pub struct Afterglow {
    area: Option<Area>,
    last: Vec<Light>,
    /// Each with the time it began to fade.
    fading: Vec<(Light, f64)>,
}

impl Afterglow {
    /// Takes the missiles' lights of this frame in `area`, `time` ticks into
    /// the game, and gives the lights of those gone since, fading.
    pub fn step(&mut self, area: Area, now: &[Light], time: f64) -> Vec<Light> {
        let went_back = self.fading.iter().any(|&(_, start)| start > time);
        if self.area != Some(area) || went_back {
            self.fading.clear();
            self.last.clear();
            self.area = Some(area);
        }
        for light in &self.last {
            let near = |other: &&Light| {
                other.glow == light.glow
                    && (other.at.x - light.at.x).hypot(other.at.y - light.at.y) < SAME_LIGHT
            };
            if !now.iter().any(|other| near(&other)) && self.fading.len() < MOST {
                self.fading.push((*light, time));
            }
        }
        self.last.clear();
        self.last.extend_from_slice(now);
        self.fading.retain(|&(_, start)| time - start < FADE_TICKS);
        self.fading
            .iter()
            .filter_map(|&(light, start)| {
                let left = 1.0 - (time - start) / FADE_TICKS;
                let radius = (f64::from(light.radius) * left).round() as u8;
                (radius > 0).then_some(Light { radius, ..light })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::light_field::Glow;
    use d1_core::math::Vec2;

    fn fire(x: f32) -> Light {
        Light {
            at: Vec2::new(x, 10.0),
            radius: 8,
            glow: Glow::Fire,
        }
    }

    #[test]
    fn a_gone_light_fades_and_goes() {
        let mut glow = Afterglow::default();
        let area = Area::Dungeon(3);
        assert!(glow.step(area, &[fire(10.0)], 0.0).is_empty());
        // Flying on: the same light, nothing fades.
        assert!(glow.step(area, &[fire(10.5)], 1.0).is_empty());
        // Gone: it fades where it was.
        let first = glow.step(area, &[], 2.0);
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].at.x, first[0].radius), (10.5, 8));
        let later = glow.step(area, &[], 7.0);
        assert_eq!(later[0].radius, 4);
        assert!(glow.step(area, &[], 12.5).is_empty(), "faded away");
    }

    #[test]
    fn another_level_forgets_them() {
        let mut glow = Afterglow::default();
        glow.step(Area::Dungeon(3), &[fire(10.0)], 0.0);
        assert!(glow.step(Area::Dungeon(4), &[], 1.0).is_empty());
    }
}
