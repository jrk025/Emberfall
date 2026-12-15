//! Nest levels (17–20, from Hellfire): the Caves' shapes, grown over:
//! pools of slime instead of lava, and no rivers or fences. See "Nest" in
//! `docs/mechanics/dungeons.md`.

use super::caves::{self, FLOOR, MIN_FLOOR, ROCK};
use super::nest_data::{
    GROWTHS, ISLANDS, POOLS, ROCK_VARIANTS, STAIRS_DOWN, STAIRS_TOWN, STAIRS_UP, VARIANTS,
};
use super::{Generated, Mask, Rooms, ThemeFacts, swap_some, tile_to_pillar};
use crate::rng::Rng;

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: ROCK,
    floor_tile: FLOOR,
    up_trigger: 65,
    down_triggers: &[62],
    town_triggers: &[(79, 17)],
    specials: &[],
    specials_beside: &[],
};

/// How many of the four kinds of slime pools a level must have.
const MIN_POOL_KINDS: usize = 3;

pub(super) fn generate(rng: &mut Rng, depth: u8) -> Generated {
    let first = super::leads_to_town(depth);
    loop {
        let floor = caves::lay_out(rng, false);
        if floor.count() < MIN_FLOOR || !caves::all_connected(&floor) {
            continue;
        }
        let mut tiles = caves::tiles_from_floor(&floor, rng);
        let mut protected = Mask::default();
        // The first level's only way up leads straight to town.
        let up = if first { STAIRS_TOWN } else { STAIRS_UP };
        let Some(up) = up.place_protected(&mut tiles, &mut protected, rng, -1) else {
            continue;
        };
        let down = if super::is_bottom(depth) {
            None
        } else {
            let down = STAIRS_DOWN.place_protected(&mut tiles, &mut protected, rng, -1);
            if down.is_none() {
                continue;
            }
            down
        };
        let mut kinds = 0;
        for (pool, percent) in &POOLS {
            let before = tiles.clone();
            caves::scatter(pool, *percent, &mut tiles, &protected, rng);
            kinds += usize::from(tiles != before);
        }
        if kinds < MIN_POOL_KINDS {
            continue;
        }
        for (set, percent) in &ISLANDS {
            caves::scatter(set, *percent, &mut tiles, &protected, rng);
        }
        swap_some(&ROCK_VARIANTS, &mut tiles, &protected, rng);
        for (set, percent) in &GROWTHS {
            caves::scatter(set, *percent, &mut tiles, &protected, rng);
        }
        swap_some(&VARIANTS, &mut tiles, &protected, rng);
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        let up = (ux + 1, uy + 3);
        return Generated {
            tiles,
            arrive_from_above: up,
            arrive_from_below: down.map_or(up, |(x, y)| {
                let (x, y) = tile_to_pillar(x, y);
                (x + 3, y + 1)
            }),
            arrive_from_town: first.then_some(up),
            // Like the Caves', its walls never turn see-through.
            rooms: Rooms::none(),
            set_piece_at: None,
            quest_entrances: Vec::new(),
            gate_at: None,
            chambers: None,
        };
    }
}
