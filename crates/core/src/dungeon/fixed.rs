//! Levels made from fixed maps (DUN files) instead of a generator: the
//! quest levels (see `docs/mechanics/quest-levels.md`).

use d1_formats::{Dun, DunLayer};

use super::{Dungeon, Mask, Rooms, Theme, TileGrid, cathedral, layer_entries};
use crate::level::{GridPos, Level};
use crate::monster_data::dun_monster;
use crate::object_data::object_tables;
use crate::quest_level::QuestLevel;
use crate::rng::Rng;

/// Grid square of a map file's square (0, 0).
const MAP_ORIGIN: i32 = super::DUN_ORIGIN;

/// The tiles of `dun` laid at tile (0, 0) over the theme's fill: the map's
/// empty spots become plain floor. The mask says which tiles the map set.
fn lay_out(theme: Theme, dun: &Dun) -> (TileGrid, Mask) {
    let facts = theme.facts();
    let mut tiles = TileGrid::filled(facts.fill_tile);
    let mut set = Mask::default();
    for y in 0..dun.height as i32 {
        for x in 0..dun.width as i32 {
            match dun.tiles[y as usize * dun.width + x as usize] as u8 {
                0 => tiles.set(x, y, facts.floor_tile),
                tile => {
                    tiles.set(x, y, tile);
                    set.set(x, y, true);
                }
            }
        }
    }
    (tiles, set)
}

/// Things a map file places: a table index (monster type or object kind)
/// and the square.
type Placed = Vec<(usize, GridPos)>;

/// The monsters and objects a map file places.
fn map_things(dun: &Dun) -> (Placed, Placed) {
    let on_grid = |(x, y): GridPos| (x + MAP_ORIGIN, y + MAP_ORIGIN);
    let monsters = layer_entries(dun, DunLayer::Monsters)
        .into_iter()
        .filter_map(|(n, at)| Some((dun_monster(n)?, on_grid(at))))
        .collect();
    let tables = object_tables();
    let objects = layer_entries(dun, DunLayer::Objects)
        .into_iter()
        .filter_map(|(n, at)| Some((tables.from_dun(n)?.0, on_grid(at))))
        .collect();
    (monsters, objects)
}

/// A level of `theme` built from map files: `start` is how it looks at
/// first (its monsters and objects come from it), `opened` how it looks
/// once its walls have opened. `depth` is the dungeon level it counts as,
/// `arrival` where the hero appears, `palette` which of the theme's
/// palettes it uses (0–3). Rooms for see-through walls are found from the
/// floor tiles, like on generated levels; the Cathedral's plain floor
/// gets its random variants (the same in both looks).
pub fn from_maps(
    theme: Theme,
    depth: u8,
    (start, opened): (&Dun, &Dun),
    arrival: GridPos,
    palette: usize,
    seed: u64,
) -> Dungeon {
    let (mut tiles, set) = lay_out(theme, start);
    let (mut changed_tiles, _) = lay_out(theme, opened);
    let rooms = Rooms::find(&tiles, theme.facts().floor_tile);
    if theme == Theme::Cathedral {
        let mut rng = Rng::new(seed);
        for (x, y) in TileGrid::positions() {
            let variant = match rng.below(3) {
                1 => cathedral::tile::Floor22,
                2 => cathedral::tile::Floor23,
                _ => continue,
            };
            for grid in [&mut tiles, &mut changed_tiles] {
                if grid.get(x, y) == cathedral::tile::Floor && !set.get(x, y) {
                    grid.set(x, y, variant);
                }
            }
        }
    }
    let (map_monsters, map_objects) = map_things(start);
    Dungeon {
        depth,
        theme,
        tiles,
        arrive_from_above: arrival,
        arrive_from_below: None,
        arrive_from_town: None,
        palette,
        rooms,
        set_piece: None,
        set_piece_size: (0, 0),
        quest_entrances: Vec::new(),
        changed_tiles,
        map_monsters,
        map_objects,
        gate: None,
        chambers: None,
        switches: Vec::new(),
    }
}

/// Loads quest level `q` from the game files and builds it with its
/// theme's tile and pillar data: the level as it starts, and as it looks
/// once its walls have opened. Its palette is the theme's second (the
/// Poisoned Water Supply has its own, see [`QuestLevel::palette`]).
pub fn load(
    assets: &mut d1_assets::Assets,
    q: QuestLevel,
    seed: u64,
) -> d1_assets::Result<(Dungeon, Level, Level)> {
    let (start, opened) = q.map_files();
    let start = assets.dun(start)?;
    let opened = assets.dun(opened)?;
    let dungeon = from_maps(
        q.theme(),
        q.depth(),
        (&start, &opened),
        q.arrival(),
        1,
        seed ^ q as u64,
    );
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

    /// A 3 × 2 map: two wall tiles, the rest empty, one monster and one
    /// object.
    pub(crate) fn tiny_map(wall: u16) -> Dun {
        let mut monsters = vec![0; 6 * 4];
        monsters[6 + 2] = 1; // zombie at (2, 1)
        let mut objects = vec![0; 6 * 4];
        objects[3 * 6 + 5] = 1; // lever at (5, 3)
        Dun {
            width: 3,
            height: 2,
            tiles: vec![wall, 0, 0, 0, 0, wall],
            layers: vec![vec![0; 24], monsters, objects],
        }
    }

    #[test]
    fn a_map_file_becomes_a_level() {
        let start = tiny_map(1);
        let opened = tiny_map(2);
        let d = from_maps(Theme::Catacombs, 6, (&start, &opened), (17, 17), 1, 0);
        assert_eq!(d.tiles.get(0, 0), 1);
        assert_eq!(d.changed_tiles.get(0, 0), 2);
        assert_eq!(d.tiles.get(1, 0), 3, "empty spots are floor");
        assert_eq!(d.tiles.get(10, 10), 12, "outside the map: the fill");
        assert_eq!(d.depth, 6);
        assert_eq!(d.arrive_from_above, (17, 17));
        assert_eq!(d.arrive_from_below, None);
        assert_eq!(d.map_monsters.len(), 1);
        assert_eq!(d.map_monsters[0].1, (18, 17));
        assert_eq!(
            d.map_objects,
            [(crate::object_data::object("lever"), (21, 19))]
        );
        assert_ne!(d.rooms.get((18, 16)), 0, "the floor is a room");
    }

    #[test]
    fn cathedral_floors_vary_but_not_the_maps_own_tiles() {
        let mut map = tiny_map(13); // plain floor, set by the map
        map.width = 40;
        map.height = 1;
        map.tiles = vec![0; 40];
        map.tiles[0] = 13;
        map.layers.clear();
        let d = from_maps(Theme::Cathedral, 3, (&map, &map), (16, 16), 1, 5);
        assert_eq!(d.tiles.get(0, 0), 13);
        let varied = (1..40).filter(|&x| d.tiles.get(x, 0) != 13).count();
        assert!(varied > 10, "{varied}");
        assert_eq!(d.tiles, d.changed_tiles);
    }
}
