//! What gives light in the area, and how dark it is there (see
//! `docs/mechanics/lighting.md`).

use super::{Area, World};
use crate::dungeon::Theme;
use crate::level::{GRID_SIZE, GridPos, grid_position};
use crate::light::{self, LightMap};
use crate::light_field::{Glow, Light};
use crate::math::Vec2;
use crate::missile::{Flare, Kind};

impl World {
    /// Fills `map` with this area's light, `alpha` (0–1) of the way from
    /// the previous tick to the current one: none needed in town (never
    /// dark); in the dungeon, darkness except around the lights.
    pub fn light(&self, map: &mut LightMap, alpha: f32) {
        if self.area == Area::Town {
            map.reset(0);
            return;
        }
        let theme = self.dungeon.as_ref().map(|d| d.theme);
        map.copy_from(&self.ground_glow().1);
        map.set_dim(light::is_dim(theme));
        for light in self.lights(alpha) {
            if light.glow != Glow::Ground {
                map.add_light(light.at, light.radius);
            }
        }
    }

    /// The squares whose ground glows, and the darkness with only their
    /// light (see "Dim light" in `docs/mechanics/lighting.md`).
    fn ground_glow(&self) -> &(Vec<GridPos>, LightMap) {
        self.ground_glow.get_or_init(|| {
            let theme = self.dungeon.as_ref().map(|d| d.theme);
            let level = &self.map.level;
            let size = GRID_SIZE as i32;
            let squares: Vec<GridPos> = (0..size)
                .flat_map(|y| (0..size).map(move |x| (x, y)))
                .filter(|&at| level.pillar(at).is_some_and(|p| glows(theme, p)))
                .collect();
            let mut map = LightMap::new(light::BLACK);
            map.set_dim(true);
            if let Some(radius) = theme.and_then(glow_radius) {
                for &(x, y) in &squares {
                    map.add_light(Vec2::new(x as f32, y as f32), radius);
                }
            }
            (squares, map)
        })
    }

    /// The lights of bolts, flames and portals, `alpha` (0–1) of the way
    /// from the previous tick to the current one.
    pub fn missile_lights(&self, alpha: f32) -> impl Iterator<Item = Light> + '_ {
        self.missiles.iter().filter_map(move |m| {
            let (radius, glow) = missile_light(m.kind)?;
            Some(Light {
                at: grid_position(m.interpolated_position(alpha)),
                radius,
                glow,
            })
        })
    }

    /// The flashes of lightning just cast, for the smooth light only (the
    /// original has none): each new piece of a bolt lights the room blue
    /// for a moment, and the flash shrinks to its own light within
    /// [`FLASH_TICKS`] ticks.
    pub fn flashes(&self) -> impl Iterator<Item = Light> + '_ {
        self.missiles.iter().filter_map(|m| {
            let young = matches!(m.kind, Kind::Lightning { .. } | Kind::LightningWall)
                && m.age < FLASH_TICKS;
            young.then(|| Light {
                at: Vec2::new(m.square.0 as f32, m.square.1 as f32),
                radius: flash_radius(m.age),
                glow: Glow::Blue,
            })
        })
    }

    /// Every light in the area, `alpha` (0–1) of the way from the previous
    /// tick to the current one.
    pub fn lights(&self, alpha: f32) -> Vec<Light> {
        let in_town = self.area == Area::Town;
        // The heroes' own.
        let mut lights: Vec<Light> = self
            .heroes()
            .map(|(_, hero)| Light {
                at: grid_position(hero.interpolated_position(alpha)),
                radius: if in_town {
                    LANTERN_RADIUS
                } else {
                    light::PLAYER_RADIUS
                },
                glow: Glow::White,
            })
            .collect();
        // Bolts, flames and portals light up what is around them.
        lights.extend(self.missile_lights(alpha));
        // Unique monsters carry a small light while alive.
        let uniques = self.monsters.values();
        lights.extend(
            uniques
                .filter(|m| m.light_radius() > 0 && m.is_alive())
                .map(|m| Light {
                    at: grid_position(m.interpolated_position(alpha)),
                    radius: m.light_radius(),
                    glow: Glow::White,
                }),
        );
        // Torches, candles, braziers…
        lights.extend(self.object_lights().map(|(square, radius)| Light {
            at: Vec2::new(square.0 as f32, square.1 as f32),
            radius,
            glow: Glow::Fire,
        }));
        if let Some(radius) = self.dungeon.as_ref().and_then(|d| glow_radius(d.theme)) {
            lights.extend(self.ground_glow().0.iter().map(|&(x, y)| Light {
                at: Vec2::new(x as f32, y as f32),
                radius,
                glow: Glow::Ground,
            }));
        }
        if in_town {
            lights.extend(TOWN_LAMPS.iter().map(|&((x, y), radius)| Light {
                at: Vec2::new(x, y),
                radius,
                glow: Glow::Fire,
            }));
        }
        lights
    }
}

/// How far the glowing ground of a theme gives light, if it has any.
fn glow_radius(theme: Theme) -> Option<u8> {
    match theme {
        Theme::Nest => Some(9),
        Theme::Crypt => Some(3),
        _ => None,
    }
}

/// The Crypt's pillars with lava in them.
const CRYPT_LAVA: [u16; 83] = [
    124, 128, 130, 132, 133, 134, 135, 139, 141, 143, 145, 156, 164, 166, 167, 168, 169, 170, 182,
    190, 192, 195, 196, 199, 200, 254, 266, 273, 276, 281, 282, 283, 284, 285, 286, 287, 288, 290,
    302, 316, 434, 435, 436, 437, 445, 446, 447, 453, 457, 460, 466, 470, 477, 479, 484, 485, 486,
    490, 507, 537, 557, 559, 561, 563, 564, 568, 569, 572, 578, 580, 584, 585, 589, 592, 593, 594,
    595, 596, 597, 598, 599, 600, 601,
];

/// Does `pillar` glow, on a level of `theme`?
fn glows(theme: Option<Theme>, pillar: u16) -> bool {
    match theme {
        Some(Theme::Nest) => (381..=456).contains(&pillar),
        Some(Theme::Crypt) => CRYPT_LAVA.contains(&pillar),
        _ => false,
    }
}

/// For how many ticks a new piece of lightning flashes.
const FLASH_TICKS: u32 = 3;
/// How far a flash reaches when it starts.
const FLASH_RADIUS: u8 = 9;

/// How far a flash `age` ticks old reaches.
fn flash_radius(age: u32) -> u8 {
    let shrunk = age.min(u32::from(FLASH_RADIUS)) as u8 * 2;
    FLASH_RADIUS.saturating_sub(shrunk).max(4)
}

/// The Cathedral in town, in pillars (left, top, right, bottom): its walls
/// are so tall that lamps light them all the way up.
pub const CATHEDRAL_WALLS: [f32; 4] = [16.0, 8.0, 31.0, 29.0];

/// How far a hero's light reaches in town.
const LANTERN_RADIUS: u8 = 6;
/// Where lamps and windows give light in town, and how far.
const TOWN_LAMPS: [((f32, f32), u8); 10] = [
    ((21.0, 29.0), 8), // the torches on both sides of the Cathedral's door
    ((28.0, 29.0), 8),
    ((62.0, 64.0), 8), // the smith's forge
    ((55.0, 80.0), 7), // Pepin's house
    ((55.0, 63.0), 8), // the tavern
    ((62.0, 71.0), 6), // at the fountain, where Cain stands
    ((71.0, 84.0), 5), // Farnham's bottles
    ((80.0, 21.0), 7), // Adria's hut
    ((43.0, 67.0), 6), // Gillian's house
    ((11.0, 53.0), 5), // Wirt
];

/// What a flare's light looks like.
fn flare_glow(color: Flare) -> Glow {
    match color {
        Flare::Orange | Flare::Yellow => Glow::Fire,
        Flare::Blue | Flare::Bone => Glow::Blue,
        Flare::Red => Glow::Red,
    }
}

/// How far a missile's light reaches and what it looks like, if it gives
/// any.
fn missile_light(kind: Kind) -> Option<(u8, Glow)> {
    use crate::missile::Blast;
    Some(match kind {
        Kind::Firebolt | Kind::Fireball | Kind::MagmaBall | Kind::Elemental => (8, Glow::Fire),
        Kind::HolyBolt | Kind::BoneSpirit => (8, Glow::Pale),
        Kind::BloodStar => (8, Glow::Red),
        Kind::Flare(color) => (8, flare_glow(color)),
        Kind::Blast(blast) => (
            8,
            match blast {
                Blast::Small | Blast::Big => Glow::Fire,
                Blast::Blood => Glow::Red,
                Blast::Flare(color) => flare_glow(color),
                Blast::Spark => Glow::Blue,
                _ => Glow::Pale,
            },
        ),
        Kind::FireWall | Kind::FlameWave => (6, Glow::Fire),
        Kind::ChargedBolt { .. } => (5, Glow::Blue),
        Kind::Lightning { .. } | Kind::LightningWall | Kind::NovaBall => (4, Glow::Blue),
        Kind::Rune(_) => (5, Glow::Pale),
        Kind::Doom => (6, Glow::Fire),
        Kind::Inferno { delay: 0 } => (5, Glow::Fire),
        Kind::Guardian => (10, Glow::Fire),
        Kind::TownPortal => (10, Glow::Blue),
        Kind::RedPortal => (10, Glow::Red),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{TOWN_FROM_BELOW, TOWN_STAIRS_DOWN};

    #[test]
    fn a_flash_shrinks_to_the_bolts_own_light() {
        let radii: Vec<u8> = (0..FLASH_TICKS).map(flash_radius).collect();
        assert_eq!(radii, [9, 7, 5]);
        assert!(flash_radius(50) >= 4, "never smaller than the bolt's own");
    }

    #[test]
    fn the_cathedral_door_has_light() {
        let (left, top, right, bottom) = (16, 8, 31, 29);
        assert_eq!(
            CATHEDRAL_WALLS,
            [left, top, right, bottom].map(|v| v as f32)
        );
        assert!((left..=right).contains(&TOWN_STAIRS_DOWN.0) && TOWN_STAIRS_DOWN.1 == bottom);
        let near = |(x, y): GridPos| {
            TOWN_LAMPS.iter().any(|&((lx, ly), radius)| {
                (lx - x as f32).abs().max((ly - y as f32).abs()) < f32::from(radius) / 2.0
            })
        };
        assert!(near(TOWN_STAIRS_DOWN) && near(TOWN_FROM_BELOW));
    }
}
