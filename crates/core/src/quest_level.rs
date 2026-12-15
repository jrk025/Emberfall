//! The four quest levels: places of their own made from fixed maps (DUN
//! files) instead of a generator, reached from an entrance on a dungeon
//! level. See `docs/mechanics/quest-levels.md`.

use crate::direction::Direction;
use crate::dungeon::Theme;
use crate::level::GridPos;
use crate::object::TileRect;
use crate::quest::QuestId;

/// One of the quest levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum QuestLevel {
    /// King Leoric's tomb, below level 3.
    SkeletonKing,
    /// The Chamber of Bone, below level 6.
    ChamberOfBone,
    /// The Poisoned Water Supply, below level 2.
    PoisonedWater,
    /// Archbishop Lazarus' lair, through the red portal on level 15.
    Lazarus,
}

/// The Lazarus level's big magic circle: once both books are read,
/// stepping onto it opens the way to Lazarus.
pub const LAZARUS_CIRCLE: GridPos = (35, 36);
/// Where the big circle carries the hero: Lazarus' stage.
pub const LAZARUS_STAGE: GridPos = (35, 46);
/// The tiles the big circle opens.
pub const LAZARUS_CIRCLE_OPENS: TileRect = ((7, 11), (13, 18));

/// What reading one of the books on the Lazarus level does: the book's
/// square, where the hero is carried to, and the tiles it opens. The
/// hero must stand on the small circle one square south-west of it.
pub const VILE_BOOKS: [(GridPos, GridPos, TileRect); 2] = [
    ((26, 45), (27, 29), ((1, 1), (9, 10))),
    ((45, 46), (43, 29), ((11, 1), (20, 10))),
];

/// The levers, skull levers and crucified skeletons of a quest level that
/// open part of it: the object's square, its group, and the tiles it
/// opens once every object of the group is pulled or broken.
pub type SwitchPlace = (GridPos, u8, TileRect);

/// The ancient tome in the Chamber of Bone.
pub const BONE_TOME: GridPos = (23, 37);

impl QuestLevel {
    /// All four.
    pub const ALL: [QuestLevel; 4] = [
        QuestLevel::SkeletonKing,
        QuestLevel::ChamberOfBone,
        QuestLevel::PoisonedWater,
        QuestLevel::Lazarus,
    ];

    /// The quest it belongs to.
    pub fn quest(self) -> QuestId {
        match self {
            QuestLevel::SkeletonKing => QuestId::KingLeoric,
            QuestLevel::ChamberOfBone => QuestId::ChamberOfBone,
            QuestLevel::PoisonedWater => QuestId::PoisonedWater,
            QuestLevel::Lazarus => QuestId::Lazarus,
        }
    }

    /// The quest level of quest `quest`, if it has one.
    pub fn of(quest: QuestId) -> Option<QuestLevel> {
        QuestLevel::ALL.into_iter().find(|q| q.quest() == quest)
    }

    /// Its name as the player sees it.
    pub fn name(self) -> &'static str {
        match self {
            QuestLevel::SkeletonKing => "Skeleton King's Lair",
            QuestLevel::ChamberOfBone => "Chamber of Bone",
            QuestLevel::PoisonedWater => "Poisoned Water Supply",
            QuestLevel::Lazarus => "Archbishop Lazarus' Lair",
        }
    }

    /// The dungeon level its entrance is on (also the level its monsters,
    /// traps and items count as).
    pub fn depth(self) -> u8 {
        self.quest().data().level
    }

    /// Its look.
    pub fn theme(self) -> Theme {
        match self {
            QuestLevel::SkeletonKing | QuestLevel::Lazarus => Theme::Cathedral,
            QuestLevel::ChamberOfBone => Theme::Catacombs,
            QuestLevel::PoisonedWater => Theme::Caves,
        }
    }

    /// Its map files: how it looks at first (its monsters and objects come
    /// from this one too), and how it looks once its walls have opened.
    pub fn map_files(self) -> (&'static str, &'static str) {
        match self {
            QuestLevel::SkeletonKing => {
                ("levels\\l1data\\sklkng2.dun", "levels\\l1data\\sklkng1.dun")
            }
            QuestLevel::ChamberOfBone => (
                "levels\\l2data\\bonecha1.dun",
                "levels\\l2data\\bonecha2.dun",
            ),
            QuestLevel::PoisonedWater => (
                "levels\\l3data\\foulwatr.dun",
                "levels\\l3data\\foulwatr.dun",
            ),
            QuestLevel::Lazarus => ("levels\\l1data\\vile2.dun", "levels\\l1data\\vile1.dun"),
        }
    }

    /// Where the hero arrives.
    pub fn arrival(self) -> GridPos {
        match self {
            QuestLevel::SkeletonKing => (83, 44),
            QuestLevel::ChamberOfBone => (70, 40),
            QuestLevel::PoisonedWater => (31, 83),
            QuestLevel::Lazarus => LAZARUS_CIRCLE,
        }
    }

    /// The square that leads back: stairs, or on the Lazarus level the
    /// red portal that opens once he is dead.
    pub fn exit(self) -> GridPos {
        match self {
            QuestLevel::SkeletonKing => (82, 42),
            QuestLevel::ChamberOfBone => (70, 39),
            QuestLevel::PoisonedWater => (30, 83),
            QuestLevel::Lazarus => (35, 32),
        }
    }

    /// The way back is a red portal rather than stairs.
    pub fn exit_is_portal(self) -> bool {
        self == QuestLevel::Lazarus
    }

    /// Coming back, the hero appears one square this way from the
    /// entrance.
    pub fn back_step(self) -> Direction {
        match self {
            QuestLevel::SkeletonKing | QuestLevel::ChamberOfBone => Direction::SouthEast,
            QuestLevel::PoisonedWater => Direction::SouthWest,
            QuestLevel::Lazarus => Direction::South,
        }
    }

    /// The palette file: each quest level has a fixed one. The Poisoned
    /// Water Supply's water turns `clean` once its quest is done.
    pub fn palette(self, clean: bool) -> &'static str {
        match self {
            QuestLevel::SkeletonKing | QuestLevel::Lazarus => "levels\\l1data\\l1_2.pal",
            QuestLevel::ChamberOfBone => "levels\\l2data\\l2_2.pal",
            QuestLevel::PoisonedWater if clean => "levels\\l3data\\l3pwater.pal",
            QuestLevel::PoisonedWater => "levels\\l3data\\l3pfoul.pal",
        }
    }

    /// The objects that open parts of the level (see [`SwitchPlace`]).
    pub fn switches(self) -> &'static [SwitchPlace] {
        match self {
            QuestLevel::SkeletonKing => &[
                ((64, 34), 1, ((20, 7), (23, 10))),
                ((64, 59), 2, ((20, 14), (21, 16))),
                ((27, 37), 3, ((8, 1), (15, 11))),
                ((46, 35), 3, ((8, 1), (15, 11))),
                ((49, 53), 3, ((8, 1), (15, 11))),
                ((27, 53), 3, ((8, 1), (15, 11))),
            ],
            QuestLevel::ChamberOfBone => &[
                ((37, 30), 1, ((17, 0), (21, 5))),
                ((37, 46), 2, ((13, 0), (16, 5))),
            ],
            QuestLevel::PoisonedWater | QuestLevel::Lazarus => &[],
        }
    }

    /// Its quest monsters (unique monster ids) and their squares.
    pub fn uniques(self) -> &'static [(&'static str, GridPos)] {
        match self {
            QuestLevel::SkeletonKing => &[("skeleton_king", (35, 47))],
            QuestLevel::Lazarus => &[
                ("arch_bishop_lazarus", (32, 46)),
                ("red_vex", (40, 45)),
                ("black_jade", (38, 49)),
            ],
            QuestLevel::ChamberOfBone | QuestLevel::PoisonedWater => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unique_data::unique_index;

    #[test]
    fn each_quest_level_belongs_to_its_quest() {
        for q in QuestLevel::ALL {
            assert_eq!(QuestLevel::of(q.quest()), Some(q));
            for &(id, _) in q.uniques() {
                assert!(unique_index(id).is_some(), "{id}");
            }
        }
        assert_eq!(QuestLevel::of(QuestId::Butcher), None);
        let depths = QuestLevel::ALL.map(QuestLevel::depth);
        assert_eq!(depths, [3, 6, 2, 15]);
    }
}
