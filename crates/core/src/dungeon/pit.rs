//! The pit's hall (our own): two of the Cathedral's pillared chambers
//! joined by arches, closed all round, where the pit's waves of monsters
//! come (see `docs/mechanics/pit.md`).

use super::{Dungeon, Rooms, Theme, cathedral, tile_to_pillar};
use crate::level::{GridPos, Level};
use crate::rng::Rng;

/// The hall's floor tiles: the corners, both included.
pub const HALL: ((i32, i32), (i32, i32)) = ((15, 15), (38, 24));

/// Where the hero arrives: the hallway between the two chambers.
pub fn arrival() -> GridPos {
    tile_to_pillar(27, 20)
}

/// Where the way out opens: the middle of the west chamber.
pub fn passage() -> GridPos {
    tile_to_pillar(20, 20)
}

/// The hall's squares (floor and the walls around it).
pub fn squares() -> impl Iterator<Item = GridPos> {
    let ((left, top), (right, bottom)) = HALL;
    let (x0, y0) = tile_to_pillar(left, top);
    let (x1, y1) = tile_to_pillar(right + 1, bottom + 1);
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

/// The hall's layout; `seed` decides its decorations and lamps.
fn layout(seed: u64) -> Dungeon {
    let theme = Theme::Cathedral;
    let tiles = cathedral::arena(&mut Rng::new(seed));
    let mut rooms = Rooms::find(&tiles, theme.facts().floor_tile);
    rooms.fix(&tiles, &cathedral::ROOM_FIXES);
    Dungeon {
        depth: 1,
        theme,
        changed_tiles: tiles.clone(),
        tiles,
        arrive_from_above: arrival(),
        arrive_from_below: None,
        arrive_from_town: None,
        palette: 1,
        rooms,
        set_piece: None,
        set_piece_size: (0, 0),
        quest_entrances: Vec::new(),
        map_monsters: Vec::new(),
        map_objects: Vec::new(),
        gate: None,
        chambers: None,
        switches: Vec::new(),
    }
}

/// Builds the pit's hall with the Cathedral's tile and pillar data (it
/// never changes, so both looks are the same).
pub fn load(
    assets: &mut d1_assets::Assets,
    seed: u64,
) -> d1_assets::Result<(Dungeon, Level, Level)> {
    let dungeon = layout(seed);
    let files = dungeon.theme.files();
    let til = assets.mega_tiles(files.til)?;
    let flags = assets.pillar_flags(files.sol)?;
    let opened = dungeon.build_tiles(&dungeon.changed_tiles, &til, flags.clone());
    let level = dungeon.build_level(&til, flags);
    Ok((dungeon, level, opened))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hall_is_closed_with_the_hero_and_the_way_out_inside() {
        for seed in 0..20 {
            let d = layout(seed);
            let tile = |p: GridPos| super::super::pillar_to_tile(p);
            let ((left, top), (right, bottom)) = HALL;
            let dirt = d.tiles.get(0, 0);
            for p in [arrival(), passage()] {
                let (x, y) = tile(p);
                assert!((left..=right).contains(&x) && (top..=bottom).contains(&y));
                assert_ne!(d.tiles.get(x, y), dirt, "seed {seed} {p:?}");
            }
            // Nothing but dirt outside the hall and its walls.
            for y in 0..40 {
                for x in 0..40 {
                    let near =
                        (left - 1..=right + 1).contains(&x) && (top - 1..=bottom + 1).contains(&y);
                    if !near {
                        assert_eq!(d.tiles.get(x, y), dirt, "seed {seed} {x}, {y}");
                    }
                }
            }
        }
    }
}
