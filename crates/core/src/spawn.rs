//! Filling a new dungeon level with monsters: which types it gets, how many
//! monsters, where the groups go, and its unique monsters with their packs
//! (see `docs/mechanics/monsters.md` and `uniques.md`).

use crate::direction::Direction;
use crate::level::{GRID_SIZE, GridPos, Level};
use crate::light::{MAX_RADIUS, Vision};
use crate::monster::Monster;
use crate::monster_data::{kind_index, monster_kinds};
use crate::path::step;
use crate::quest::{QuestId, Quests};
use crate::rng::Rng;
use crate::unique_data::{Pack, uniques};

/// Most monsters a level can hold (the original's limit, minus the room it
/// keeps for summoned ones).
pub const MAX_MONSTERS: usize = 190;
/// Most monster types one level can have (the golem counts).
const MAX_KINDS: usize = 24;
/// The graphics budget of one level's monster types.
const BUDGET: u32 = 4000;
/// One monster per this many open squares.
const SQUARES_PER_MONSTER: usize = 30;
/// Monsters are placed in the middle 80×80 squares of the grid.
const PLACE_MIN: i32 = 16;
const PLACE_SIZE: u32 = 80;

/// Picks the monster types of dungeon level `depth`: random types that live
/// there, while their graphics fit in the budget. The golem's graphics are
/// always reserved first (the Golem spell needs them), like the original,
/// and then those of the `reserved` types (the level's quest monsters).
pub fn level_kinds(depth: u8, rng: &mut Rng, reserved: &[usize]) -> Vec<usize> {
    // Level 16 always has the same two (Diablo comes from his chamber).
    if depth == crate::dungeon::DIABLO_DEPTH {
        return ["advocate", "blood_knight"]
            .into_iter()
            .filter_map(kind_index)
            .collect();
    }
    let kinds = monster_kinds();
    let mut used = kind_index("golem").map_or(0, |g| kinds[g].budget)
        + reserved.iter().map(|&k| kinds[k].budget).sum::<u32>();
    let mut count = 1 + reserved.len(); // the golem and the reserved types
    let mut candidates: Vec<usize> = (0..kinds.len())
        .filter(|&k| kinds[k].appears_on(depth) && !reserved.contains(&k))
        .collect();
    let mut chosen = Vec::new();
    while !candidates.is_empty() && count < MAX_KINDS && used < BUDGET {
        // Types that no longer fit are out.
        candidates.retain(|&k| kinds[k].budget <= BUDGET - used);
        if candidates.is_empty() {
            break;
        }
        let k = candidates.swap_remove(rng.below(candidates.len() as u32) as usize);
        used += kinds[k].budget;
        count += 1;
        chosen.push(k);
    }
    chosen
}

/// The squares that can be seen from around the stairs (radius 15): no
/// monster is placed there, so none waits right where the player arrives.
pub fn seen_from_stairs(level: &Level, stairs: &[GridPos]) -> Vision {
    let mut vision = Vision::new();
    for &(x, y) in stairs {
        for dy in -2..2 {
            for dx in -2..2 {
                vision.look(level, (x + dx, y + dy), MAX_RADIUS);
            }
        }
    }
    vision
}

/// The quest a quest monster (by its unique id) belongs to.
pub fn unique_quest(id: &str) -> Option<QuestId> {
    Some(match id {
        "gharbad_the_weak" => QuestId::Gharbad,
        "zhar_the_mad" => QuestId::Zhar,
        "snotspill" => QuestId::OgdensSign,
        "lachdanan" => QuestId::Lachdanan,
        "warlord_of_blood" => QuestId::WarlordOfBlood,
        "the_butcher" => QuestId::Butcher,
        "skeleton_king" => QuestId::KingLeoric,
        "arch_bishop_lazarus" | "red_vex" | "black_jade" => QuestId::Lazarus,
        _ => return None,
    })
}

/// The unique monsters that live on dungeon level `depth`, in the
/// original order: those of a type the level has (`kinds`), and the quest
/// monsters of `quests` that belong on this level (their types come with
/// them; the Butcher has his own place, see [`quest_kinds`]).
pub fn level_uniques(depth: u8, kinds: &[usize], quests: &Quests) -> Vec<usize> {
    uniques()
        .iter()
        .enumerate()
        .filter(|(_, u)| {
            let (own, _) = hellfire_kinds(depth);
            u.level == depth
                && if u.quest {
                    unique_quest(&u.id).is_some_and(|q| quests.on_level(q, depth))
                } else {
                    kinds.contains(&u.kind_index()) || own.contains(&u.kind.as_str())
                }
        })
        .map(|(i, _)| i)
        .collect()
}

/// The monster types that always live on a level of Hellfire's: those of its
/// boss, who is alone, and those that also join its random groups.
fn hellfire_kinds(depth: u8) -> (&'static [&'static str], &'static [&'static str]) {
    match depth {
        18 => (&[], &["hork_spawn"]),
        19 => (&["hork_demon"], &["hork_spawn"]),
        20 => (&["hell_bug"], &[]),
        24 => (&["na_krul"], &["arch_lich"]),
        _ => (&[], &[]),
    }
}

/// The monster types the quests of dungeon level `depth` bring along:
/// reserved before the random types are picked, like the original. The
/// first list is only for the quest monsters themselves; the second also
/// joins the level's random groups (the Warlord's steel lords,
/// Lachdanan's blood knights).
pub fn quest_kinds(depth: u8, quests: &Quests) -> (Vec<usize>, Vec<usize>) {
    let mut reserved = Vec::new();
    let mut scatter = Vec::new();
    for u in uniques() {
        let Some(quest) = unique_quest(&u.id) else {
            continue;
        };
        let here = quests.on_level(quest, depth)
            && (u.level == depth || (u.id == "the_butcher" && quest == QuestId::Butcher));
        if !here || reserved.contains(&u.kind_index()) {
            continue;
        }
        reserved.push(u.kind_index());
        if matches!(quest, QuestId::WarlordOfBlood | QuestId::Lachdanan) {
            scatter.push(u.kind_index());
        }
    }
    let (alone, groups) = hellfire_kinds(depth);
    scatter.extend(groups.iter().copied().filter_map(kind_index));
    let always = alone.iter().chain(groups).copied();
    reserved.extend(always.filter_map(kind_index));
    (reserved, scatter)
}

/// A monster placed on a new level.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    /// The monster.
    pub monster: Monster,
    /// For a member of a pack that stays with its unique: the unique's
    /// index in the list.
    pub leader: Option<usize>,
}

/// Most monsters in a unique's pack.
const PACK_SIZE: usize = 8;

/// Places a level's monsters: first its unique monsters (`uniques`, see
/// [`level_uniques`]) with their packs, then one monster per 30 open
/// squares in groups of one type (single monsters on level 1; deeper, half
/// the groups have 2–3 (level 2) or 3–5 monsters), never in sight of the
/// stairs. `free` says which squares are open and empty.
#[allow(clippy::too_many_arguments)]
pub fn place_monsters(
    level: &Level,
    free: &dyn Fn(GridPos) -> bool,
    kinds: &[usize],
    fixed: &[(usize, GridPos)],
    uniques: &[(usize, Option<GridPos>)],
    depth: u8,
    stairs: &[GridPos],
    rng: &mut Rng,
) -> Vec<Placed> {
    let mut placer = Placer {
        level,
        free,
        seen: seen_from_stairs(level, stairs),
        taken: vec![false; GRID_SIZE * GRID_SIZE],
        placed: Vec::new(),
    };
    // The quests' monsters on their squares first.
    for &(kind, square) in fixed {
        placer.taken[Placer::index(square)] = true;
        placer.add(kind, &[square], None, rng);
    }
    for &(unique, square) in uniques {
        placer.place_unique(unique, square, rng);
    }
    if kinds.is_empty() {
        return placer.placed;
    }

    let open = (PLACE_MIN..PLACE_MIN + PLACE_SIZE as i32)
        .flat_map(|y| (PLACE_MIN..PLACE_MIN + PLACE_SIZE as i32).map(move |x| (x, y)))
        .filter(|&p| !level.flags(p).solid())
        .count();
    let total = (placer.placed.len() + open / SQUARES_PER_MONSTER).min(MAX_MONSTERS);
    let mut failures = 0;
    while placer.placed.len() < total && failures < 100 {
        let kind = kinds[rng.below(kinds.len() as u32) as usize];
        let size = if depth == 1 || rng.below(2) == 0 {
            1
        } else if depth == 2 || depth >= crate::dungeon::CRYPT_DEPTH {
            2 + rng.below(2) as usize
        } else {
            3 + rng.below(3) as usize
        };
        let size = size.min(total - placer.placed.len());
        let group = placer.place_group(size, None, rng);
        if group.is_empty() {
            failures += 1;
            continue;
        }
        placer.add(kind, &group, None, rng);
    }
    placer.placed
}

/// The state of filling one level.
struct Placer<'a> {
    level: &'a Level,
    free: &'a dyn Fn(GridPos) -> bool,
    /// What can be seen from the stairs: kept empty.
    seen: Vision,
    /// Squares given to a monster already.
    taken: Vec<bool>,
    placed: Vec<Placed>,
}

impl Placer<'_> {
    fn index((x, y): GridPos) -> usize {
        y as usize * GRID_SIZE + x as usize
    }

    /// Can a monster go on `p`?
    fn can_place(&self, p: GridPos) -> bool {
        let range = PLACE_MIN..PLACE_MIN + PLACE_SIZE as i32;
        range.contains(&p.0)
            && range.contains(&p.1)
            && (self.free)(p)
            && !self.taken[Self::index(p)]
            && !self.seen.is_explored(p)
    }

    /// A random square to start from.
    fn random_square(rng: &mut Rng) -> GridPos {
        (
            PLACE_MIN + rng.below(PLACE_SIZE) as i32,
            PLACE_MIN + rng.below(PLACE_SIZE) as i32,
        )
    }

    /// Finds squares for a group of `size`: up to 10 tries, the last one
    /// counts. A group wanders from a random free square (or, for a pack,
    /// from a square next to its leader) and stays in that square's room;
    /// a leashed pack also stays within 3 squares of where it started.
    fn place_group(
        &mut self,
        size: usize,
        pack: Option<(GridPos, bool)>,
        rng: &mut Rng,
    ) -> Vec<GridPos> {
        let mut group: Vec<GridPos> = Vec::new();
        for _ in 0..10 {
            for &p in &group {
                self.taken[Self::index(p)] = false;
            }
            group.clear();
            let start = match pack {
                Some((leader, _)) => step(leader, Direction::ALL[rng.below(8) as usize]),
                None => {
                    let start = (0..1000).find_map(|_| {
                        let p = Self::random_square(rng);
                        self.can_place(p).then_some(p)
                    });
                    let Some(start) = start else { break };
                    start
                }
            };
            let leashed = pack.is_some_and(|(_, leashed)| leashed);
            let room = self.level.room(start);
            let (mut x, mut y) = start;
            let mut misses = 0;
            while group.len() < size && misses < 100 {
                let near = (x - start.0).abs() < 4 && (y - start.1).abs() < 4;
                if self.can_place((x, y)) && self.level.room((x, y)) == room && (near || !leashed) {
                    self.taken[Self::index((x, y))] = true;
                    group.push((x, y));
                } else {
                    misses += 1;
                }
                x += rng.below(3) as i32 - 1;
                y += rng.below(3) as i32 - 1;
            }
            if group.len() >= size {
                break;
            }
        }
        group
    }

    /// Puts monsters of `kind` on `squares`; pack members get the
    /// leader's (by index) bonuses.
    fn add(
        &mut self,
        kind: usize,
        squares: &[GridPos],
        pack: Option<(usize, bool)>,
        rng: &mut Rng,
    ) {
        for &p in squares {
            let mut monster = Monster::spawn(kind, p, rng);
            let mut leader = None;
            if let Some((index, leashed)) = pack {
                monster.join_pack(&self.placed[index].monster);
                leader = leashed.then_some(index);
            }
            self.placed.push(Placed { monster, leader });
        }
    }

    /// Places unique monster `unique`: on `square` if it has a fixed one,
    /// else on a random square with room around it, then its pack (if it
    /// has one) of up to 8 of its type.
    fn place_unique(&mut self, unique: usize, square: Option<GridPos>, rng: &mut Rng) {
        let data = &uniques()[unique];
        let Some(square) = square.or_else(|| self.unique_square(rng)) else {
            return;
        };
        let kind = data.kind_index();
        let mut monster = Monster::spawn(kind, square, rng);
        monster.make_unique(unique);
        self.taken[Self::index(square)] = true;
        let index = self.placed.len();
        self.placed.push(Placed {
            monster,
            leader: None,
        });
        if data.pack != Pack::None {
            let leashed = data.pack == Pack::Leashed;
            let size = PACK_SIZE.min(MAX_MONSTERS.saturating_sub(self.placed.len()));
            let group = self.place_group(size, Some((square, leashed)), rng);
            self.add(kind, &group, Some((index, leashed)), rng);
        }
    }

    /// A random free square for a unique, preferring one with at least 9
    /// free squares in the 6×6 block around it (the first 1000 crowded
    /// squares are passed over).
    fn unique_square(&self, rng: &mut Rng) -> Option<GridPos> {
        let mut crowded = 0;
        for _ in 0..10_000 {
            let p = Self::random_square(rng);
            if crowded < 1000 {
                let room = (p.1 - 3..p.1 + 3)
                    .flat_map(|y| (p.0 - 3..p.0 + 3).map(move |x| (x, y)))
                    .filter(|&q| self.can_place(q))
                    .count();
                if room < 9 {
                    crowded += 1;
                    continue;
                }
            }
            if self.can_place(p) {
                return Some(p);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monster_data::Availability;
    use d1_formats::PillarFlags;

    #[test]
    fn levels_get_types_that_live_there_within_the_budget() {
        let kinds = monster_kinds();
        for depth in 1..=15 {
            for seed in 0..20 {
                let chosen = level_kinds(depth, &mut Rng::new(seed), &[]);
                assert!(!chosen.is_empty(), "level {depth}");
                let budget: u32 = chosen.iter().map(|&k| kinds[k].budget).sum();
                assert!(budget + 386 <= BUDGET, "level {depth}: {budget}");
                for &k in &chosen {
                    assert!(kinds[k].appears_on(depth));
                    assert_ne!(kinds[k].availability, Availability::Never);
                }
            }
        }
        // Level 16 always has advocates and blood knights.
        let ids: Vec<&str> = level_kinds(16, &mut Rng::new(3), &[])
            .into_iter()
            .map(|k| kinds[k].id.as_str())
            .collect();
        assert_eq!(ids, ["advocate", "blood_knight"]);
        // Level 1's six types all fit, so every game gets all of them.
        let mut level1 = level_kinds(1, &mut Rng::new(5), &[]);
        level1.sort();
        let mut all: Vec<usize> = (0..kinds.len())
            .filter(|&k| kinds[k].appears_on(1))
            .collect();
        all.sort();
        assert_eq!(level1, all);
    }

    #[test]
    fn monsters_fill_open_ground_away_from_the_stairs() {
        // An open 112×112 field: 80×80 placeable squares → 213 monsters,
        // capped at 190.
        let level = Level::filled(0, vec![PillarFlags(0)]);
        let free = |_: GridPos| true;
        let zombie = kind_index("zombie").unwrap();
        let stairs = [(56, 56)];
        let placed = place_monsters(
            &level,
            &free,
            &[zombie],
            &[],
            &[],
            3,
            &stairs,
            &mut Rng::new(9),
        );
        let monsters: Vec<Monster> = placed.iter().map(|p| p.monster).collect();
        assert_eq!(monsters.len(), MAX_MONSTERS);
        let mut squares: Vec<GridPos> = monsters.iter().map(|m| m.square).collect();
        squares.sort();
        squares.dedup();
        assert_eq!(squares.len(), monsters.len(), "one per square");
        for m in &monsters {
            // Sight reaches 15 squares in a rough circle: nothing within 10.
            let (dx, dy) = (m.square.0 - 56, m.square.1 - 56);
            assert!(
                dx.abs().max(dy.abs()) > 10,
                "too close to the stairs: {:?}",
                m.square
            );
            assert!((16..96).contains(&m.square.0) && (16..96).contains(&m.square.1));
        }
    }
}
