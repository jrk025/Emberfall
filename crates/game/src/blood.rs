//! Blood from dying monsters: it flies, lands on floors and walls, runs
//! down, spreads and dries (see `docs/mechanics/blood.md`). Not in the
//! original. Purely visual: the game logic never reads it and it isn't
//! saved. Bodies whose death wasn't seen get already dried blood.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::ops::Range;

use d1_core::level::{GridPos, Level, grid_position, pillar_center};
use d1_core::light_field::LightField;
use d1_core::math::Vec2;
use d1_core::monster::{Mode, Monster, MonsterId};
use d1_core::monster_data::{MonsterKind, monster_kinds};
use d1_core::rng::Rng;
use d1_core::world::{Area, World};
use d1_render::{SpriteBatch, Stain, StainKind, StainPlane};

use crate::blood_shapes::{
    BEFORE_RUNNING, DROPS, LEFT_FEET, POOLS, RIGHT_FEET, SPLASHES, SPLINTERS, STREAKS,
    WALL_SPLASHES,
};
use crate::footprints::Walker;
use crate::level_view::LevelSprites;

/// One area keeps no more stains; then the oldest go, so many at once.
const MOST: usize = 8000;
const GO_AT_ONCE: usize = 800;
/// How fast drops fall, in pixels per second per second.
const GRAVITY: f32 = 620.0;
/// Higher than this above the foot of a wall there is no blood, in pixels.
const WALL_TOP: f32 = 74.0;
/// So far from a dying monster blood still gets to a wall, in pillars.
const WALL_REACH: i32 = 3;
/// Seconds until blood begins to dry, and how many that takes.
const WET: f32 = 5.0;
const DRIES: f32 = 45.0;
/// Seconds until a footprint is gone.
const PRINT_LASTS: f32 = 90.0;
/// Smaller stains don't make soles wet.
const PUDDLE: f32 = 0.3;

/// How a stain comes about.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Growth {
    /// All of it at once.
    AtOnce,
    /// It falls within a moment.
    Falls,
    /// It spreads slowly.
    Spreads,
    /// It hits a wall and runs down.
    Runs,
    /// It was stepped there, and is trodden away again.
    Print {
        /// How much was on the sole.
        strong: f32,
    },
}

impl Growth {
    /// How much of the stain is there `age` seconds after it began.
    fn amount(self, age: f32) -> f32 {
        // Fast at first, then slower.
        let part = |seconds: f32| 1.0 - (1.0 - (age / seconds).clamp(0.0, 1.0)).powi(2);
        match self {
            _ if age < 0.0 => 0.0,
            Growth::AtOnce | Growth::Print { .. } => 1.0,
            Growth::Falls => 0.3 + 0.7 * part(0.18),
            Growth::Spreads => part(5.0),
            Growth::Runs => BEFORE_RUNNING * part(0.1) + (1.0 - BEFORE_RUNNING) * part(6.0),
        }
    }
}

/// A stain that stays.
#[derive(Debug, Clone, Copy)]
struct Mark {
    stain: Stain,
    growth: Growth,
    /// Seconds since it began; below 0 it hasn't yet.
    age: f32,
}

impl Mark {
    /// Brings its look up to date.
    fn refresh(&mut self) {
        self.stain.amount = self.growth.amount(self.age);
        self.stain.dry = match self.stain.kind {
            StainKind::Molten => self.age / 9.0,
            _ => (self.age - WET) / DRIES,
        }
        .clamp(0.0, 1.0);
        if let Growth::Print { strong } = self.growth {
            // Too thin to shine.
            self.stain.dry = self.stain.dry.max(0.4);
            self.stain.strength = strong * (1.0 - self.age / PRINT_LASTS).clamp(0.0, 1.0);
        }
    }
}

/// A drop in the air.
#[derive(Debug, Clone, Copy)]
struct Drop {
    kind: StainKind,
    /// Seconds until it leaves the body.
    wait: f32,
    /// Above which place of the level grid, and how high, in pixels.
    at: Vec2,
    height: f32,
    /// Pillars per second over the floor, and pixels per second upward.
    speed: Vec2,
    rising: f32,
    size: f32,
    /// It jumped off from where another one fell.
    second: bool,
}

/// Fine blood that hangs in the air for a moment.
#[derive(Debug, Clone, Copy)]
struct Mist {
    kind: StainKind,
    /// Where it is, as for a [`Drop`].
    at: Vec2,
    height: f32,
    speed: Vec2,
    size: f32,
    age: f32,
    lasts: f32,
}

/// Where a flying drop ends.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Floor,
    Wall(StainPlane),
    /// Behind a wall or too high on it: nobody sees it.
    Gone,
}

/// The blood of one area.
#[derive(Debug, Default)]
struct Scene {
    marks: Vec<Mark>,
    /// The stains on each pillar, oldest first, and what the pillar looked
    /// like then: a door that opens takes its stains along.
    on_pillars: HashMap<GridPos, Vec<(usize, u16)>>,
    /// Dying monsters that have bled.
    bled: Vec<MonsterId>,
    /// Where bodies have their blood.
    bodies: HashSet<GridPos>,
}

/// All blood of a game.
#[derive(Debug)]
pub struct Blood {
    scenes: HashMap<Area, Scene>,
    /// The area shown.
    here: Area,
    drops: Vec<Drop>,
    mist: Vec<Mist>,
    /// The heroes here, who may have blood on their soles.
    walkers: HashMap<u8, Walker>,
    rng: Rng,
    /// Seconds that have gone by since the last step.
    waiting: f32,
}

impl Blood {
    /// No blood yet. What comes is as random as `seed`.
    pub fn new(seed: u64) -> Blood {
        Blood {
            scenes: HashMap::new(),
            here: Area::Town,
            drops: Vec::new(),
            mist: Vec::new(),
            walkers: HashMap::new(),
            rng: Rng::new(seed),
            waiting: 0.0,
        }
    }

    /// Forgets everything (another game).
    pub fn clear(&mut self) {
        self.scenes.clear();
        self.forget_air();
        self.waiting = 0.0;
    }

    /// Forgets what flies and who walks.
    fn forget_air(&mut self) {
        self.drops.clear();
        self.mist.clear();
        self.walkers.clear();
    }

    /// `seconds` of the game go by; the next [`Blood::step`] uses them.
    pub fn wait(&mut self, seconds: f32) {
        self.waiting += seconds;
    }

    /// Moves everything on, and lets those bleed that have just died.
    pub fn step(&mut self, world: &World, sprites: &LevelSprites) {
        let seconds = std::mem::take(&mut self.waiting).min(0.1);
        if self.here != world.area {
            self.here = world.area;
            self.forget_air();
        }
        let mut scene = self.scenes.remove(&self.here).unwrap_or_default();
        let ground = Ground {
            level: &world.map.level,
            sprites,
        };
        for mark in &mut scene.marks {
            mark.age += seconds;
            mark.refresh();
        }
        scene.bled.retain(|id| world.monsters.get(*id).is_some());
        for (id, m) in world.monsters.iter() {
            if m.mode == Mode::Dying && !scene.bled.contains(&id) {
                scene.bled.push(id);
                scene.bodies.insert(m.square);
                self.bleed(&mut scene, &ground, m, world);
            }
        }
        for body in &world.corpses {
            if scene.bodies.insert(body.square)
                && let Some(kind) = blood_of(&monster_kinds()[body.kind])
            {
                dried(&mut scene, &ground, body.square, kind);
            }
        }
        self.fly(&mut scene, &ground, seconds);
        self.walk(&mut scene, &ground, world);
        scene.forget_old();
        self.scenes.insert(self.here, scene);
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.rng.unit_f32()
    }

    /// `m` has just died.
    fn bleed(&mut self, scene: &mut Scene, ground: &Ground, m: &Monster, world: &World) {
        let Some(kind) = blood_of(m.data()) else {
            return;
        };
        let kind = if m.petrified > 0 {
            StainKind::Bone // a statue breaks
        } else {
            kind
        };
        let bone = kind == StainKind::Bone;
        let body = grid_position(m.interpolated_position(1.0));
        let way = away_from_killer(m, body, world).unwrap_or_else(|| {
            let angle = self.between(0.0, TAU);
            Vec2::new(angle.cos(), angle.sin())
        });
        let angle = way.y.atan2(way.x);
        let big = if m.unique.is_some() { 1.2 } else { 1.0 };

        // What falls there in one piece. The rest flies on its own.
        let much = self.between(0.7, 1.15) * big;
        let radius = if bone {
            self.between(0.8, 1.2) * big
        } else {
            self.between(0.45, 1.05) * much
        };
        let turn = angle + self.between(-0.6, 0.6);
        let far = if bone { 0.3 } else { 0.42 * radius } + self.between(-0.1, 0.15);
        let thrown = Mark {
            stain: Stain {
                shape: pick(&mut self.rng, if bone { SPLINTERS } else { SPLASHES }),
                turn: turn_of(turn),
                radius,
                ..stain(kind)
            },
            growth: Growth::Falls,
            age: -0.12,
        };
        let there = body + Vec2::new(turn.cos(), turn.sin()) * far;
        scene.add_floor(ground, there, thrown);
        if !bone {
            // What runs out of the body.
            for _ in 0..1 + self.rng.below(2) {
                let off = Vec2::new(self.between(-0.3, 0.3), self.between(-0.3, 0.3));
                let pool = Mark {
                    stain: Stain {
                        shape: pick(&mut self.rng, POOLS),
                        turn: self.rng.below(32) as u8,
                        radius: self.between(0.35, 1.0) * much,
                        ..stain(kind)
                    },
                    growth: Growth::Spreads,
                    age: -self.between(0.3, 1.5),
                };
                scene.add_floor(ground, body + off, pool);
            }
            self.splash_walls(scene, ground, (body, way), kind);
        }

        // It spurts: every jet has its own way, strength and moment.
        let count = if bone { 12.0 } else { 34.0 * much };
        let jets = 2 + self.rng.below(4);
        for jet in 0..jets {
            let aside = if jet == 0 { 0.3 } else { 1.5 };
            let turn = angle + self.between(-aside, aside);
            let wide = self.between(0.12, 0.8);
            let fast = self.between(1.6, 5.4);
            let rising = self.between(10.0, 170.0);
            let wait = jet as f32 * self.between(0.0, 0.11);
            let drops = count / jets as f32 * self.between(0.5, 1.5);
            for _ in 0..drops as u32 {
                let turn = turn + self.between(-wide, wide) * self.rng.unit_f32();
                let fast = fast * self.between(0.15, 1.0);
                // Many are small, a few are big.
                let big = self.rng.unit_f32().powi(3);
                let drop = Drop {
                    kind,
                    wait: wait + self.between(0.0, 0.07),
                    at: body,
                    height: self.between(16.0, 46.0),
                    speed: Vec2::new(turn.cos(), turn.sin()) * fast,
                    rising: rising + self.between(-30.0, 40.0),
                    size: 1.5 + 3.6 * big,
                    second: false,
                };
                self.drops.push(drop);
            }
        }
        for _ in 0..5 + self.rng.below(5) {
            let off = Vec2::new(self.between(-0.2, 0.2), self.between(-0.2, 0.2));
            let puff = Mist {
                kind,
                at: body + off,
                height: self.between(18.0, 44.0),
                speed: way * self.between(0.2, 1.4) + off,
                size: self.between(8.0, 17.0),
                age: 0.0,
                lasts: self.between(0.22, 0.5),
            };
            self.mist.push(puff);
        }
    }

    /// Blood hits the walls near a monster that died on `body`, when it flies
    /// `way`. Only walls behind it show their face.
    fn splash_walls(
        &mut self,
        scene: &mut Scene,
        ground: &Ground,
        (body, way): (Vec2, Vec2),
        kind: StainKind,
    ) {
        let square = (body.x.round() as i32, body.y.round() as i32);
        for plane in [StainPlane::WallAlongX, StainPlane::WallAlongY] {
            let Some((far, wall)) = ground.wall_behind(square, plane) else {
                continue;
            };
            let along_x = plane == StainPlane::WallAlongX;
            // How much of it flies toward the wall, and along it.
            let (toward, slant) = if along_x {
                (-way.y, way.x)
            } else {
                (-way.x, way.y)
            };
            // Right beside a wall some gets there whatever the blow.
            if toward < 0.3 && far > 1 {
                continue;
            }
            let strong = toward.max(0.0) * (1.0 - 0.2 * (far - 1) as f32);
            let along = (slant / toward.max(0.5) * far as f32).clamp(-1.0, 1.0);
            for burst in 0..1 + self.rng.below(3) {
                // The first is the big one; others hit beside it.
                let (smaller, aside) = if burst == 0 { (1.0, 0.3) } else { (0.6, 0.9) };
                let along = along + self.between(-aside, aside);
                let foot = if along_x {
                    Vec2::new(body.x + along, wall)
                } else {
                    Vec2::new(wall, body.y + along)
                };
                let radius = (self.between(0.65, 1.05) + 0.5 * strong) * smaller;
                let lowest = (radius * 31.0).max(22.0);
                let mark = Mark {
                    stain: Stain {
                        shape: pick(&mut self.rng, WALL_SPLASHES),
                        turn: self.rng.below(2) as u8,
                        radius,
                        ..stain(kind)
                    },
                    growth: Growth::Runs,
                    age: -0.08 * (far as f32 + burst as f32),
                };
                let height = self.between(lowest, lowest + 18.0);
                scene.add_wall(ground, (foot, height), plane, mark);
            }
        }
    }

    /// The drops go on for `seconds`; those that arrive leave a stain.
    fn fly(&mut self, scene: &mut Scene, ground: &Ground, seconds: f32) {
        self.mist.retain_mut(|puff| {
            puff.age += seconds;
            puff.at += puff.speed * seconds;
            puff.age < puff.lasts
        });
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|drop| {
            if drop.wait > 0.0 {
                drop.wait -= seconds;
                return true;
            }
            let before = drop.at;
            drop.at += drop.speed * seconds;
            drop.height += drop.rising * seconds;
            drop.rising -= GRAVITY * seconds;
            let Some(end) = ground.end_of(before, drop) else {
                return true;
            };
            if drop.kind != StainKind::Bone {
                self.arrive(scene, ground, (before, drop), end);
            }
            false
        });
        // Those that have just jumped off come after them.
        drops.append(&mut self.drops);
        self.drops = drops;
    }

    /// `drop`, which was above `before` a moment ago, has come to its end.
    fn arrive(
        &mut self,
        scene: &mut Scene,
        ground: &Ground,
        (before, drop): (Vec2, &Drop),
        end: End,
    ) {
        let fast = drop.speed.length();
        let angle = drop.speed.y.atan2(drop.speed.x);
        let radius = (0.02 + 0.05 * drop.size) * self.between(0.8, 1.25);
        let mark = |shape, turn, radius, growth| Mark {
            stain: Stain {
                shape,
                turn,
                radius,
                ..stain(drop.kind)
            },
            growth,
            age: 0.0,
        };
        match end {
            End::Floor => {
                // The faster over the floor, the longer its streak.
                let mark = if fast > 1.1 {
                    let long = radius * (1.15 + 0.12 * fast);
                    let shape = pick(&mut self.rng, STREAKS);
                    mark(shape, turn_of(angle), long, Growth::AtOnce)
                } else {
                    let turn = self.rng.below(32) as u8;
                    mark(pick(&mut self.rng, DROPS), turn, radius, Growth::AtOnce)
                };
                scene.add_floor(ground, drop.at, mark);
                if drop.size > 2.8 && !drop.second {
                    self.jump_off(drop, angle);
                }
            }
            End::Wall(plane) => {
                let foot = match plane {
                    StainPlane::WallAlongX => Vec2::new(drop.at.x, before.y.round() - 0.5),
                    _ => Vec2::new(before.x.round() - 0.5, drop.at.y),
                };
                let turn = self.rng.below(32) as u8;
                // Big ones run down.
                let mark = if drop.size > 2.4 {
                    let shape = pick(&mut self.rng, WALL_SPLASHES);
                    mark(shape, turn, radius * 2.0, Growth::Runs)
                } else {
                    mark(pick(&mut self.rng, DROPS), turn, radius, Growth::AtOnce)
                };
                scene.add_wall(ground, (foot, drop.height), plane, mark);
            }
            End::Gone => {}
        }
    }

    /// Small drops jump on from where the big `drop` fell.
    fn jump_off(&mut self, drop: &Drop, angle: f32) {
        for _ in 0..2 + self.rng.below(3) {
            let turn = angle + self.between(-1.1, 1.1);
            let fast = self.between(0.5, 1.8);
            let small = Drop {
                wait: 0.0,
                height: 1.0,
                speed: Vec2::new(turn.cos(), turn.sin()) * fast,
                rising: self.between(40.0, 110.0),
                size: self.between(1.0, 1.7),
                second: true,
                ..*drop
            };
            self.drops.push(small);
        }
    }

    /// The heroes walk, and whoever comes from blood leaves prints.
    fn walk(&mut self, scene: &mut Scene, ground: &Ground, world: &World) {
        for (id, hero) in world.heroes() {
            let at = grid_position(hero.interpolated_position(1.0));
            let walker = self.walkers.entry(id).or_insert_with(|| Walker::new(at));
            let Some(step) = walker.walk_to(at) else {
                continue;
            };
            if let Some((kind, wet)) = scene.puddle_at(step.at) {
                walker.wade(kind, wet);
                continue; // nobody sees a print in a puddle
            }
            let Some((kind, strong)) = step.print else {
                continue;
            };
            let feet = if step.left { LEFT_FEET } else { RIGHT_FEET };
            let shape = pick(&mut self.rng, feet);
            let angle = step.angle + self.between(-0.12, 0.12);
            let print = Mark {
                stain: Stain {
                    shape,
                    turn: turn_of(angle),
                    radius: 0.23,
                    ..stain(kind)
                },
                growth: Growth::Print { strong },
                age: 0.0,
            };
            scene.add_floor(ground, step.at, print);
        }
    }

    /// The stains on the floor or on the wall of the pillar at `pos`, which
    /// looks like `pillar` now.
    pub fn stains(&self, pos: GridPos, pillar: u16, floor: bool) -> impl Iterator<Item = &Stain> {
        let scene = self.scenes.get(&self.here);
        let here = scene.and_then(|s| Some((s, s.on_pillars.get(&pos)?)));
        here.into_iter().flat_map(move |(scene, list)| {
            let same = list.iter().filter(move |(_, then)| *then == pillar);
            same.map(|(index, _)| &scene.marks[*index].stain)
                .filter(move |s| s.amount > 0.0 && (s.plane == StainPlane::Floor) == floor)
        })
    }

    /// Draws what is in the air.
    pub fn draw(&self, batch: &mut SpriteBatch, light: Option<&LightField>) {
        let color = |kind, at| {
            let bright = match (kind, light) {
                (StainKind::Molten, _) => 1.0,
                (_, Some(light)) => light.at(at).0,
                (_, None) => 0.8,
            };
            color_of(kind).map(|c| (f32::from(c) * bright) as u8)
        };
        for puff in &self.mist {
            let part = puff.age / puff.lasts;
            let at = world_point(puff.at);
            let size = puff.size * (0.6 + 0.9 * part);
            let corner = [at.x - size / 2.0, at.y - puff.height - size / 2.0];
            let [r, g, b] = color(puff.kind, puff.at);
            // Its size gives it a shape of its own.
            let own = (puff.size * 25.0) as u8;
            let alpha = (150.0 * (1.0 - part)) as u8;
            batch.smoke(
                corner.map(f32::round),
                [size as u16; 2],
                own,
                [r, g, b, alpha],
            );
        }
        for drop in self.drops.iter().filter(|drop| drop.wait <= 0.0) {
            let [r, g, b] = color(drop.kind, drop.at);
            // A short trail shows the way it flies.
            for (back, part) in [(0.03, 0.55), (0.015, 0.8), (0.0, 1.0)] {
                let at = world_point(drop.at - drop.speed * back);
                let height = drop.height - drop.rising * back;
                // One to three of the pictures' own pixels.
                let size = (drop.size * part * 0.6).round().max(1.0);
                let corner = [at.x - size / 2.0, at.y - height - size / 2.0];
                batch.rect(corner.map(f32::round), [size; 2], [r, g, b, 255]);
            }
        }
    }
}

/// The color of what is in the air.
fn color_of(kind: StainKind) -> [u8; 3] {
    match kind {
        StainKind::Blood => [150, 12, 8],
        StainKind::OldBlood => [92, 14, 12],
        StainKind::Acid => [140, 154, 20],
        StainKind::Molten => [255, 130, 30],
        StainKind::Bone => [196, 182, 148],
    }
}

impl Scene {
    /// A stain on the floor around `at`, a place of the level grid.
    fn add_floor(&mut self, ground: &Ground, at: Vec2, mut mark: Mark) {
        let middle = world_point(at);
        mark.stain.middle = [middle.x.round(), middle.y.round()];
        mark.stain.plane = StainPlane::Floor;
        mark.refresh();
        let radius = mark.stain.radius;
        let reach = |v: f32| reach(v, radius);
        for pos in reach(at.x).flat_map(|x| reach(at.y).map(move |y| (x, y))) {
            if let Some(pillar) = ground.floor(pos) {
                self.lay(pos, pillar);
            }
        }
        self.marks.push(mark);
    }

    /// A stain `height` pixels above `foot`, a place at the foot of a wall.
    fn add_wall(
        &mut self,
        ground: &Ground,
        (foot, height): (Vec2, f32),
        plane: StainPlane,
        mut mark: Mark,
    ) {
        let middle = world_point(foot);
        mark.stain.middle = [middle.x.round(), (middle.y - height).round()];
        mark.stain.plane = plane;
        mark.refresh();
        let along_x = plane == StainPlane::WallAlongX;
        let (along, face) = if along_x {
            (foot.x, foot.y)
        } else {
            (foot.y, foot.x)
        };
        let wall = (face - 0.5).round() as i32;
        for i in reach(along, mark.stain.radius) {
            let pos = if along_x { (i, wall) } else { (wall, i) };
            if let Some(pillar) = ground.wall(pos, plane) {
                self.lay(pos, pillar);
            }
        }
        self.marks.push(mark);
    }

    /// What is wet enough at `at` to stick to a sole, and how wet.
    fn puddle_at(&self, at: Vec2) -> Option<(StainKind, f32)> {
        let square = (at.x.round() as i32, at.y.round() as i32);
        let on_it = self.on_pillars.get(&square)?;
        let stains = on_it.iter().map(|(index, _)| &self.marks[*index].stain);
        let wet = stains.filter_map(|s| {
            let sticks = matches!(
                s.kind,
                StainKind::Blood | StainKind::OldBlood | StainKind::Acid
            );
            let puddle = s.plane == StainPlane::Floor && s.radius >= PUDDLE && s.amount > 0.4;
            if !sticks || !puddle || s.dry > 0.7 {
                return None;
            }
            // A pool is thick around its middle, a splash where it fell first.
            let (back, thick) = if SPLASHES.contains(&s.shape) {
                (0.42, 0.35)
            } else {
                (0.0, 0.55)
            };
            let angle = f32::from(s.turn) / 16.0 * PI;
            let middle = grid_position(Vec2::new(s.middle[0], s.middle[1]));
            let heart = middle - Vec2::new(angle.cos(), angle.sin()) * (back * s.radius);
            let away = (at - heart).length();
            (away < thick * s.radius).then_some((s.kind, 0.95 - 0.6 * s.dry))
        });
        wet.max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The next stain touches the pillar at `pos`, which looks like `pillar`.
    fn lay(&mut self, pos: GridPos, pillar: u16) {
        let next = self.marks.len();
        self.on_pillars.entry(pos).or_default().push((next, pillar));
    }

    /// Makes room when there is too much.
    fn forget_old(&mut self) {
        if self.marks.len() <= MOST {
            return;
        }
        self.marks.drain(..GO_AT_ONCE);
        self.on_pillars.retain(|_, list| {
            list.retain_mut(|(index, _)| {
                let stays = *index >= GO_AT_ONCE;
                *index = index.saturating_sub(GO_AT_ONCE);
                stays
            });
            !list.is_empty()
        });
    }
}

/// The pillars that something `radius` wide around `at` touches, on one axis.
fn reach(at: f32, radius: f32) -> std::ops::RangeInclusive<i32> {
    (at - radius - 0.5).ceil() as i32..=(at + radius + 0.5).floor() as i32
}

/// What blood can fall on.
struct Ground<'a> {
    level: &'a Level,
    sprites: &'a LevelSprites,
}

impl Ground<'_> {
    /// The pillar at `pos`, if it has a floor to lie on (no lava).
    fn floor(&self, pos: GridPos) -> Option<u16> {
        let pillar = self.level.pillar(pos)?;
        let open = !self.level.flags(pos).solid() && !self.sprites.is_lava(pillar);
        open.then_some(pillar)
    }

    /// The pillar at `pos`, if it is part of a wall that shows its face on
    /// `plane`.
    fn wall(&self, pos: GridPos, plane: StainPlane) -> Option<u16> {
        let pillar = self.level.pillar(pos)?;
        let before = match plane {
            StainPlane::WallAlongX => (pos.0, pos.1 + 1),
            _ => (pos.0 + 1, pos.1),
        };
        let closed = |pos| self.level.flags(pos).blocks_missiles();
        (closed(pos) && !closed(before)).then_some(pillar)
    }

    /// The wall on `plane` next behind `square`: how many pillars away, and
    /// where its face is.
    fn wall_behind(&self, square: GridPos, plane: StainPlane) -> Option<(i32, f32)> {
        (1..=WALL_REACH).find_map(|far| {
            let (pos, wall) = match plane {
                StainPlane::WallAlongX => ((square.0, square.1 - far), square.1 - far),
                _ => ((square.0 - far, square.1), square.0 - far),
            };
            self.wall(pos, plane).map(|_| (far, wall as f32 + 0.5))
        })
    }

    /// Where `drop` ends, if it does now; it was above `before`.
    fn end_of(&self, before: Vec2, drop: &Drop) -> Option<End> {
        let square = |at: Vec2| (at.x.round() as i32, at.y.round() as i32);
        let (from, to) = (square(before), square(drop.at));
        if from != to && self.level.flags(to).blocks_missiles() {
            let low = drop.height > 4.0 && drop.height < WALL_TOP;
            let planes = [
                (to.1 < from.1, (from.0, from.1 - 1), StainPlane::WallAlongX),
                (to.0 < from.0, (from.0 - 1, from.1), StainPlane::WallAlongY),
            ];
            let hit = planes
                .into_iter()
                .find(|(toward, pos, plane)| *toward && self.wall(*pos, *plane).is_some());
            return Some(match hit {
                Some((_, _, plane)) if low => End::Wall(plane),
                _ => End::Gone,
            });
        }
        (drop.height <= 0.0).then_some(End::Floor)
    }
}

/// A body whose death nobody saw: its blood is dry.
fn dried(scene: &mut Scene, ground: &Ground, square: GridPos, kind: StainKind) {
    let mut rng = Rng::new((square.0 as u64) << 16 | square.1 as u64);
    let body = Vec2::new(square.0 as f32, square.1 as f32);
    let angle = rng.unit_f32() * TAU;
    let way = Vec2::new(angle.cos(), angle.sin());
    let bone = kind == StainKind::Bone;
    let mark = |shape, radius| Mark {
        stain: Stain {
            shape,
            turn: turn_of(angle),
            radius,
            ..stain(kind)
        },
        growth: Growth::AtOnce,
        age: WET + DRIES,
    };
    let thrown = pick(&mut rng, if bone { SPLINTERS } else { SPLASHES });
    scene.add_floor(ground, body + way * 0.5, mark(thrown, 1.0));
    if !bone {
        scene.add_floor(ground, body, mark(pick(&mut rng, POOLS), 0.7));
    }
}

/// A stain of `kind`, all of it to be seen.
fn stain(kind: StainKind) -> Stain {
    Stain {
        middle: [0.0; 2],
        plane: StainPlane::Floor,
        kind,
        shape: 0,
        turn: 0,
        radius: 1.0,
        amount: 1.0,
        dry: 0.0,
        strength: 1.0,
    }
}

/// What a monster has inside, if anything.
fn blood_of(kind: &MonsterKind) -> Option<StainKind> {
    let family = kind.sprites.split('\\').next().unwrap_or_default();
    match family {
        "golem" => None,
        "skelaxe" | "skelbow" | "skelsd" | "sking" | "demskel" => Some(StainKind::Bone),
        "zombie" | "unrav" => Some(StainKind::OldBlood),
        "acid" => Some(StainKind::Acid),
        "magma" | "fireman" => Some(StainKind::Molten),
        _ => Some(StainKind::Blood),
    }
}

/// The way from the hero who killed `m` (the nearest who hit it) to it.
fn away_from_killer(m: &Monster, body: Vec2, world: &World) -> Option<Vec2> {
    let ways = world
        .heroes()
        .filter(|(id, _)| m.hit_by & (1 << *id) != 0)
        .map(|(_, hero)| body - grid_position(hero.interpolated_position(1.0)));
    let way = ways.min_by(|a, b| a.length().total_cmp(&b.length()))?;
    (way.length() > 0.1).then(|| way * (1.0 / way.length()))
}

/// The world pixel at a place of the level grid.
fn world_point(at: Vec2) -> Vec2 {
    let zero = pillar_center((0, 0));
    Vec2::new((at.x - at.y) * 32.0 + zero.x, (at.x + at.y) * 16.0 + zero.y)
}

/// An angle as [`Stain::turn`].
fn turn_of(angle: f32) -> u8 {
    (angle.rem_euclid(TAU) / PI * 16.0).round() as u8 % 32
}

fn pick(rng: &mut Rng, shapes: Range<u8>) -> u8 {
    shapes.start + rng.below(u32::from(shapes.end - shapes.start)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_points_are_where_pillars_are() {
        for pos in [(0, 0), (40, 17), (3, 90)] {
            let at = Vec2::new(pos.0 as f32, pos.1 as f32);
            assert_eq!(world_point(at), pillar_center(pos));
        }
    }

    #[test]
    fn only_wet_puddles_stick_to_soles() {
        let mut scene = Scene::default();
        let middle = world_point(Vec2::new(10.0, 10.0));
        let mut pool = Mark {
            stain: Stain {
                middle: [middle.x, middle.y],
                shape: POOLS.start,
                radius: 0.8,
                ..stain(StainKind::Blood)
            },
            growth: Growth::Spreads,
            age: 6.0,
        };
        pool.refresh();
        scene.lay((10, 10), 1);
        scene.marks.push(pool);
        let here = Vec2::new(10.2, 10.0);
        let (kind, wet) = scene.puddle_at(here).unwrap();
        assert!(kind == StainKind::Blood && wet > 0.8);
        assert_eq!(scene.puddle_at(Vec2::new(10.49, 10.49)), None, "its edge");
        scene.marks[0].age = WET + DRIES;
        scene.marks[0].refresh();
        assert_eq!(scene.puddle_at(here), None, "dry");
    }

    #[test]
    fn blood_comes_spreads_and_dries() {
        assert_eq!(Growth::Runs.amount(-0.1), 0.0);
        assert!(Growth::Runs.amount(0.12) < 0.6);
        assert!(Growth::Runs.amount(9.0) > 0.999);
        assert!(Growth::Spreads.amount(1.0) < Growth::Spreads.amount(3.0));
        let mut mark = Mark {
            stain: stain(StainKind::Blood),
            growth: Growth::Falls,
            age: 1.0,
        };
        mark.refresh();
        assert_eq!((mark.stain.amount, mark.stain.dry), (1.0, 0.0));
        mark.age = 100.0;
        mark.refresh();
        assert_eq!(mark.stain.dry, 1.0);
    }

    #[test]
    fn skeletons_have_no_blood() {
        let of = |id: &str| {
            let kind = d1_core::monster_data::kind_index(id).unwrap();
            blood_of(&monster_kinds()[kind])
        };
        assert_eq!(of("zombie"), Some(StainKind::OldBlood));
        assert_eq!(of("the_butcher"), Some(StainKind::Blood));
        assert_eq!(of("skeleton_axe"), Some(StainKind::Bone));
        assert_eq!(of("golem"), None);
    }

    #[test]
    fn the_oldest_blood_goes_first() {
        let mut scene = Scene::default();
        for i in 0..=MOST {
            scene.lay((i as i32 % 50, 0), 1);
            scene.marks.push(Mark {
                stain: stain(StainKind::Blood),
                growth: Growth::AtOnce,
                age: i as f32,
            });
        }
        scene.forget_old();
        assert_eq!(scene.marks.len(), MOST + 1 - GO_AT_ONCE);
        assert_eq!(scene.marks[0].age, GO_AT_ONCE as f32);
        let on_pillars: usize = scene.on_pillars.values().map(Vec::len).sum();
        assert_eq!(on_pillars, scene.marks.len());
        assert_eq!(scene.on_pillars[&(0, 0)][0].0, 0);
    }
}
