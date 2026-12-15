//! Drawing missiles: arrows, bolts, walls of fire, lightning, explosions
//! and portals, each from its `missiles\*.cl2` pictures.

use std::collections::HashMap;

use d1_assets::Assets;
use d1_core::missile::{Blast, Flare, Kind, Missile};
use d1_core::world::World;
use d1_render::{Gpu, SpriteHandle, SpriteRenderer};

use crate::level_view::Standing;
use crate::world_view::{Groups, load_groups, top_left};

/// One set of missile pictures: its file stem (`fireba` →
/// `missiles\fireba1.cl2` … `fireba16.cl2`), how many files (1: a single
/// `missiles\<stem>.cl2`), the frame width and ticks per frame of each
/// file (the last value repeats for the rest).
struct Set {
    stem: &'static str,
    files: usize,
    width: u32,
    ticks: &'static [u32],
}

/// Every set we draw (widths and speeds from the original's missile
/// table; see `docs/mechanics/spells.md`).
const SETS: &[Set] = &[
    set("arrows", 1, 96, &[1]),
    set("farrow", 16, 96, &[1]),
    set("larrow", 16, 96, &[1]),
    set("fireba", 16, 96, &[1]),
    set("holy", 16, 96, &[1]),
    set("acidbf", 16, 96, &[1]),
    set("magball", 8, 128, &[2]),
    set("firerun", 8, 96, &[2]),
    set("sklball", 9, 96, &[2]),
    set("guard", 3, 96, &[2]),
    set("portal", 2, 96, &[1, 2]),
    set("rportal", 2, 96, &[1, 1]),
    set("firewal", 2, 128, &[1]),
    set("acidpud", 2, 96, &[1]),
    set("lghning", 1, 96, &[1]),
    set("thinlght", 1, 96, &[1]),
    set("miniltng", 1, 64, &[2]),
    set("inferno", 1, 96, &[1]),
    set("bluexfr", 1, 160, &[1]),
    set("bluexbk", 1, 160, &[1]),
    set("bigexp", 1, 160, &[1]),
    set("fireplar", 1, 160, &[1]),
    set("magblos", 1, 128, &[2]),
    set("holyexpl", 1, 160, &[1]),
    set("flare", 1, 128, &[1]),
    set("flareexp", 1, 128, &[1]),
    set("acidspla", 1, 96, &[1]),
    set("manashld", 1, 96, &[1]),
    set("ressur1", 1, 96, &[1]),
    set("newexp", 1, 96, &[1]),
];

/// Those that are only in Hellfire.
const HELLFIRE_SETS: &[Set] = &[
    set("rglows1", 1, 96, &[1]),
    set("ms_ora", 16, 96, &[1]),
    set("ms_yeb", 16, 96, &[1]),
    set("ms_blb", 16, 96, &[1]),
    set("ms_reb", 16, 96, &[1]),
    set("ex_ora1", 1, 96, &[1]),
    set("ex_yel2", 1, 220, &[1]),
    set("ex_blu2", 1, 212, &[1]),
    set("ex_red3", 1, 292, &[1]),
    set("ex_blu3", 1, 292, &[1]),
    set("spawns", 8, 96, &[1]),
];

const fn set(stem: &'static str, files: usize, width: u32, ticks: &'static [u32]) -> Set {
    Set {
        stem,
        files,
        width,
        ticks,
    }
}

/// The pictures of every missile set, loaded once for the whole game.
pub struct MissileSprites {
    /// By stem: one frame list per file (one per direction for directed
    /// sets).
    sets: HashMap<&'static str, (Groups, &'static [u32])>,
}

impl MissileSprites {
    /// Loads every missile set into the atlas.
    pub fn load(
        assets: &mut Assets,
        renderer: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<MissileSprites, String> {
        let mut sets = HashMap::new();
        let hellfire = if assets.have_hellfire() {
            HELLFIRE_SETS
        } else {
            &[]
        };
        for s in SETS.iter().chain(hellfire) {
            let mut groups = Vec::new();
            if s.files == 1 {
                let name = format!("missiles\\{}.cl2", s.stem);
                // Some single files hold one frame per direction (arrows)
                // in one group; keep every group in order.
                groups.extend(load_groups(assets, renderer, gpu, &name, s.width)?);
            } else {
                for n in 1..=s.files {
                    let name = format!("missiles\\{}{n}.cl2", s.stem);
                    let file = load_groups(assets, renderer, gpu, &name, s.width)?;
                    groups.push(file.into_iter().next().unwrap_or_default());
                }
            }
            sets.insert(s.stem, (groups, s.ticks));
        }
        Ok(MissileSprites { sets })
    }

    /// Frame `frame` of file `file` of set `stem` (looping).
    fn frame(&self, stem: &str, file: usize, frame: u32) -> Option<SpriteHandle> {
        let (groups, _) = self.sets.get(stem)?;
        let frames = groups.get(file)?;
        frames.get(frame as usize % frames.len().max(1)).copied()
    }

    /// Ticks each frame of file `file` of `stem` shows.
    fn ticks(&self, stem: &str, file: usize) -> u32 {
        self.sets.get(stem).map_or(1, |(_, ticks)| {
            *ticks.get(file).or(ticks.last()).unwrap_or(&1)
        })
    }

    /// Frames in file `file` of `stem`.
    fn length(&self, stem: &str, file: usize) -> u32 {
        self.sets
            .get(stem)
            .and_then(|(g, _)| g.get(file))
            .map_or(1, |f| f.len() as u32)
    }

    /// The frame an animation that started `age` ticks ago shows.
    fn animated(&self, stem: &str, file: usize, age: u32) -> Option<SpriteHandle> {
        self.frame(stem, file, age / self.ticks(stem, file).max(1))
    }

    /// The pictures to draw for missile `m` (Flash has two: behind and in
    /// front of the hero).
    fn pictures(&self, m: &Missile) -> Vec<SpriteHandle> {
        let age = m.age + m.frame_offset;
        let directed = |stem| self.animated(stem, m.group, age);
        let still = |stem| self.animated(stem, 0, age);
        let picture = match m.kind {
            Kind::Arrow => self.frame("arrows", 0, m.group as u32),
            Kind::FireArrow => directed("farrow"),
            Kind::LightningArrow => directed("larrow"),
            Kind::Firebolt | Kind::Fireball => directed("fireba"),
            Kind::HolyBolt => directed("holy"),
            Kind::Acid => directed("acidbf"),
            Kind::MagmaBall => self.animated("magball", m.group / 2, age),
            Kind::Elemental => self.animated("firerun", m.group % 8, age),
            Kind::BoneSpirit => self.animated("sklball", m.group % 8, age),
            Kind::BloodStar => still("flare"),
            Kind::Flare(color) => directed(match color {
                Flare::Orange => "ms_ora",
                Flare::Yellow => "ms_yeb",
                Flare::Blue | Flare::Bone => "ms_blb",
                Flare::Red => "ms_reb",
            }),
            Kind::HorkSpawn => self.animated("spawns", m.group / 2, age),
            Kind::ChargedBolt { .. } => still("miniltng"),
            Kind::Lightning { thin: false } | Kind::LightningWall | Kind::NovaBall => {
                still("lghning")
            }
            Kind::Rune(_) => still("rglows1"),
            Kind::Doom => self.animated("newexp", 0, m.age),
            Kind::Lightning { thin: true } => still("thinlght"),
            Kind::FireWall | Kind::FlameWave => {
                // Starts up once, then burns on.
                let start = self.length("firewal", 0) * self.ticks("firewal", 0);
                if m.age < start {
                    self.animated("firewal", 0, m.age)
                } else {
                    self.animated("firewal", 1, age)
                }
            }
            Kind::AcidPuddle => {
                let start = self.length("acidpud", 0);
                if m.age < start {
                    self.animated("acidpud", 0, m.age)
                } else {
                    self.animated("acidpud", 1, age)
                }
            }
            Kind::Inferno { delay: 0 } => still("inferno"),
            Kind::Guardian => {
                let appear = self.length("guard", 0) * self.ticks("guard", 0);
                let vanish = self.length("guard", 2) * self.ticks("guard", 2);
                if m.age < appear {
                    self.animated("guard", 0, m.age)
                } else if m.ticks_left < vanish {
                    self.animated("guard", 2, vanish - m.ticks_left)
                } else {
                    self.animated("guard", 1, m.age - appear)
                }
            }
            Kind::TownPortal | Kind::RedPortal => {
                let stem = if m.kind == Kind::RedPortal {
                    "rportal"
                } else {
                    "portal"
                };
                let open = self.length(stem, 0) * self.ticks(stem, 0);
                if m.age < open {
                    self.animated(stem, 0, m.age)
                } else {
                    self.animated(stem, 1, m.age - open)
                }
            }
            Kind::Flash => {
                return [still("bluexbk"), still("bluexfr")]
                    .into_iter()
                    .flatten()
                    .collect();
            }
            Kind::Blast(blast) => match blast {
                Blast::Small => self.animated("magblos", 0, m.age),
                Blast::Big => self.animated("bigexp", 0, m.age),
                Blast::Holy => self.animated("holyexpl", 0, m.age),
                Blast::Blood => self.animated("flareexp", 0, m.age),
                Blast::Flare(color) => {
                    let burst = match color {
                        Flare::Orange => "ex_ora1",
                        Flare::Yellow => "ex_yel2",
                        Flare::Blue => "ex_blu2",
                        Flare::Red => "ex_red3",
                        Flare::Bone => "ex_blu3",
                    };
                    self.animated(burst, 0, m.age)
                }
                Blast::AcidSplash => self.animated("acidspla", 0, m.age),
                Blast::Spark => self.animated("lghning", 0, m.age),
                Blast::Revival => self.animated("ressur1", 0, m.age),
                Blast::Bone => self.animated("sklball", 8, m.age),
            },
            Kind::Apocalypse => self.animated("fireplar", 0, m.age),
            _ => None,
        };
        picture.into_iter().collect()
    }

    /// The Mana Shield picture around the hero.
    pub fn mana_shield(&self) -> Option<SpriteHandle> {
        self.frame("manashld", 0, 0)
    }
}

/// Adds the missiles the player can see to this frame's list.
pub fn collect(visible: &mut Vec<Standing>, world: &World, sprites: &MissileSprites, alpha: f32) {
    for m in &world.missiles {
        if m.kind.invisible() || !world.vision.is_visible(m.square) {
            continue;
        }
        let feet = m.interpolated_position(alpha);
        for sprite in sprites.pictures(m) {
            visible.push(Standing {
                pillar: m.square,
                pos: top_left(feet, sprite),
                sprite,
                recolor: 0,
                // Spells glow: they are never darkened.
                full_light: true,
            });
        }
    }
    for (id, hero) in world.heroes() {
        let seen = id == world.hero_id() || world.vision.is_visible(hero.square());
        let Some(sprite) = sprites.mana_shield() else {
            break;
        };
        if !hero.stats.mana_shield || !seen {
            continue;
        }
        let feet = hero.interpolated_position(alpha);
        visible.push(Standing {
            pillar: hero.draw_square(),
            pos: top_left(feet, sprite),
            sprite,
            recolor: 0,
            full_light: true,
        });
    }
}
