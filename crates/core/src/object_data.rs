//! The dungeon object table from `data/objects.ron`: what each kind of
//! object looks like and how it behaves in the map. What using one does is
//! in [`crate::object`]. See `docs/mechanics/objects.md`.

use std::sync::OnceLock;

use serde::Deserialize;

const OBJECTS_RON: &str = include_str!("../../../data/objects.ron");

/// One kind of object.
#[derive(Debug, Clone, Deserialize)]
pub struct ObjectKind {
    /// Our name for it, used in code and data.
    pub id: String,
    /// Its picture: `objects\<file>.cel` in the MPQ.
    pub file: String,
    /// Frame width of the picture in pixels.
    pub width: u32,
    /// Shown when the mouse is over it; objects without a name can't be
    /// used.
    #[serde(default)]
    pub name: Option<String>,
    /// The frame it shows, counting from 1.
    #[serde(default = "first_frame")]
    pub frame: u32,
    /// Frames of its animation: looping, or played once when it's used.
    #[serde(default)]
    pub frames: u32,
    /// Ticks per frame of a looping animation.
    #[serde(default)]
    pub ticks: u32,
    /// The animation loops all the time.
    #[serde(default)]
    pub animated: bool,
    /// Blocks walking.
    #[serde(default)]
    pub solid: bool,
    /// Missiles fly through it.
    #[serde(default)]
    pub missiles_pass: bool,
    /// Drawn without the level's darkness (fires and torches).
    #[serde(default)]
    pub bright: bool,
    /// A wall trap can be tied to it.
    #[serde(default)]
    pub trap_trigger: bool,
    /// Broken by hitting it.
    #[serde(default)]
    pub breakable: bool,
    /// Where a click finds it: bit 1 its own square, bit 2 the square
    /// above it on screen.
    #[serde(default)]
    pub select: u8,
    /// Radius of the light it gives (0: none).
    #[serde(default)]
    pub light: i32,
}

fn first_frame() -> u32 {
    1
}

impl ObjectKind {
    /// The picture's path in the MPQ.
    pub fn path(&self) -> String {
        format!("objects\\{}.cel", self.file)
    }
}

/// The whole table.
#[derive(Debug, Clone, Deserialize)]
pub struct ObjectTables {
    /// Every kind of object.
    pub objects: Vec<ObjectKind>,
    /// DUN files' object numbers: (number, object id, comes with a trap).
    pub dun_objects: Vec<(u16, String, bool)>,
}

impl ObjectTables {
    /// The kind of object a DUN file's object number places, and whether
    /// it's trapped.
    pub fn from_dun(&self, number: u16) -> Option<(usize, bool)> {
        let (_, id, trapped) = self.dun_objects.iter().find(|(n, _, _)| *n == number)?;
        Some((object(id), *trapped))
    }
}

/// The object table, read once.
pub fn object_tables() -> &'static ObjectTables {
    static TABLES: OnceLock<ObjectTables> = OnceLock::new();
    TABLES.get_or_init(|| ron::from_str(OBJECTS_RON).expect("data/objects.ron is checked by tests"))
}

/// The kind of object with id `id`, as an index into the table. Panics if
/// there's none (ids in code are checked by tests).
pub fn object(id: &str) -> usize {
    object_tables()
        .objects
        .iter()
        .position(|o| o.id == id)
        .unwrap_or_else(|| panic!("no object {id} in data/objects.ron"))
}

/// Kind `index` of the table.
pub fn kind(index: usize) -> &'static ObjectKind {
    &object_tables().objects[index]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_and_ids_are_unique() {
        let tables = object_tables();
        assert_eq!(
            tables.objects.len(),
            101,
            "90 of Diablo, 10 of Hellfire, our stash"
        );
        let mut ids: Vec<&str> = tables.objects.iter().map(|o| o.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), tables.objects.len());
        for (_, id, _) in &tables.dun_objects {
            object(id);
        }
    }

    #[test]
    fn spot_checks() {
        let barrel = kind(object("barrel"));
        assert_eq!(
            (barrel.file.as_str(), barrel.width, barrel.frames),
            ("barrel", 96, 9)
        );
        assert!(barrel.solid && barrel.breakable && barrel.missiles_pass);
        let torch = kind(object("torch_left"));
        assert!(torch.animated && torch.bright && !torch.solid);
        assert_eq!(torch.light, 8);
        let banner = kind(object("banner_right"));
        assert_eq!(banner.frame, 3);
        assert!(banner.name.is_none());
        let tables = object_tables();
        assert_eq!(tables.from_dun(1), Some((object("lever"), false)));
        assert_eq!(tables.from_dun(133), Some((object("small_chest"), true)));
        assert_eq!(tables.from_dun(9), None);
    }
}
