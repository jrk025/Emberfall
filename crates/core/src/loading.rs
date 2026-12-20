//! Which picture the original shows while an area loads (see "Loading
//! screens" in `docs/mechanics/cutscenes.md`).

use crate::dungeon::{Stairs, Theme};
use crate::quest_level::QuestLevel;
use crate::world::{Area, Arrival};

/// A picture shown while an area loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub enum LoadingPicture {
    /// A game begins, or a saved one is loaded.
    Game,
    /// Going to town, or from there down into the first level.
    Town,
    Cathedral,
    Catacombs,
    Caves,
    Hell,
    /// Hellfire's levels below the farmer's field.
    Nest,
    /// Hellfire's levels below the graveyard.
    Crypt,
    /// The way down to Diablo.
    LastLevel,
    /// Through the red portal of Lazarus.
    RedPortal,
}

/// The bar that fills up on a loading picture, on the 640×480 view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub struct LoadingBar {
    pub left: u32,
    pub top: u32,
    /// Its width when it is full.
    pub width: u32,
    pub height: u32,
    /// Its color in the picture's palette.
    pub color: u8,
}

impl LoadingPicture {
    /// The picture for going `from` one area `to` another, arriving the way
    /// `arrival` says: always the picture of the part of the dungeon (or the
    /// town) that is loaded. Only the way down to Diablo has one of its own.
    pub fn between(from: Area, to: Area, arrival: Arrival) -> LoadingPicture {
        // The same picture on the way into a quest level and back.
        if let (Area::Quest(quest), _) = (from, to)
            && !matches!(arrival, Arrival::Portal(_))
        {
            return LoadingPicture::of_quest(quest);
        }
        let down = arrival == Arrival::Stairs(Stairs::Down);
        match to {
            Area::Dungeon(16) if down => LoadingPicture::LastLevel,
            _ => LoadingPicture::of(to),
        }
    }

    /// The picture for a game that begins, or is loaded, in `area`: the
    /// game's own Tristram picture in town, else the area's.
    pub fn starting_in(area: Area) -> LoadingPicture {
        match area {
            Area::Town => LoadingPicture::Game,
            _ => LoadingPicture::of(area),
        }
    }

    /// The picture of `area`.
    fn of(area: Area) -> LoadingPicture {
        match area {
            Area::Town => LoadingPicture::Town,
            Area::Dungeon(depth) => match Theme::of_depth(depth) {
                Theme::Cathedral => LoadingPicture::Cathedral,
                Theme::Catacombs => LoadingPicture::Catacombs,
                Theme::Caves => LoadingPicture::Caves,
                Theme::Hell => LoadingPicture::Hell,
                Theme::Nest => LoadingPicture::Nest,
                Theme::Crypt => LoadingPicture::Crypt,
            },
            Area::Quest(quest) => LoadingPicture::of_quest(quest),
            Area::Pit => LoadingPicture::Cathedral,
        }
    }

    /// The picture of a quest level (and of the way back from it).
    fn of_quest(quest: QuestLevel) -> LoadingPicture {
        match quest {
            QuestLevel::Lazarus => LoadingPicture::RedPortal,
            QuestLevel::ChamberOfBone => LoadingPicture::Catacombs,
            QuestLevel::SkeletonKing | QuestLevel::PoisonedWater => LoadingPicture::Cathedral,
        }
    }

    /// The picture's file in `DIABDAT.MPQ` (or Hellfire's), without its ending: there is a
    /// `.cel` with the picture and a `.pal` with its colors.
    pub fn file(self) -> &'static str {
        match self {
            LoadingPicture::Game => "gendata\\cutstart",
            LoadingPicture::Town => "gendata\\cuttt",
            LoadingPicture::Cathedral => "gendata\\cutl1d",
            LoadingPicture::Catacombs => "gendata\\cut2",
            LoadingPicture::Caves => "gendata\\cut3",
            LoadingPicture::Hell => "gendata\\cut4",
            LoadingPicture::Nest => "nlevels\\cutl6",
            LoadingPicture::Crypt => "nlevels\\cutl5",
            LoadingPicture::LastLevel => "gendata\\cutgate",
            LoadingPicture::RedPortal => "gendata\\cutportr",
        }
    }

    /// Where its bar is: at the bottom, except on two pictures.
    pub fn bar(self) -> LoadingBar {
        let (top, color) = match self {
            LoadingPicture::Cathedral => (37, 138),
            LoadingPicture::Catacombs => (37, 254),
            _ => (421, 43),
        };
        LoadingBar {
            left: 53,
            top,
            width: 534,
            height: 22,
            color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_shows_the_area_it_goes_to() {
        let down = Arrival::Stairs(Stairs::Down);
        let up = Arrival::Stairs(Stairs::Up);
        let between = LoadingPicture::between;
        let level = Area::Dungeon;
        assert_eq!(
            between(Area::Town, level(1), down),
            LoadingPicture::Cathedral
        );
        assert_eq!(between(level(2), level(1), up), LoadingPicture::Cathedral);
        assert_eq!(between(level(1), Area::Town, up), LoadingPicture::Town);
        assert_eq!(between(level(4), level(5), down), LoadingPicture::Catacombs);
        assert_eq!(between(level(8), level(9), down), LoadingPicture::Caves);
        assert_eq!(between(level(14), level(15), down), LoadingPicture::Hell);
        assert_eq!(
            between(level(15), level(16), down),
            LoadingPicture::LastLevel
        );
        let portal = Arrival::Portal(0);
        assert_eq!(between(level(7), Area::Town, portal), LoadingPicture::Town);
        assert_eq!(between(Area::Town, level(16), portal), LoadingPicture::Hell);
        assert_eq!(between(Area::Town, level(18), portal), LoadingPicture::Nest);
        // Hellfire's ways from town.
        let way = |depth| Arrival::Stairs(Stairs::Town(depth));
        assert_eq!(
            between(Area::Town, level(17), way(17)),
            LoadingPicture::Nest
        );
        assert_eq!(
            between(Area::Town, level(21), way(21)),
            LoadingPicture::Crypt
        );
        assert_eq!(
            between(level(21), Area::Town, way(21)),
            LoadingPicture::Town
        );
        // A game begins where the hero is.
        assert_eq!(
            LoadingPicture::starting_in(Area::Town),
            LoadingPicture::Game
        );
        assert_eq!(LoadingPicture::starting_in(level(18)), LoadingPicture::Nest);
        assert_eq!(
            LoadingPicture::starting_in(level(10)),
            LoadingPicture::Caves
        );
    }

    #[test]
    fn quest_levels_have_one_for_both_ways() {
        for (quest, depth, picture) in [
            (QuestLevel::SkeletonKing, 3, LoadingPicture::Cathedral),
            (QuestLevel::PoisonedWater, 2, LoadingPicture::Cathedral),
            (QuestLevel::ChamberOfBone, 6, LoadingPicture::Catacombs),
            (QuestLevel::Lazarus, 15, LoadingPicture::RedPortal),
        ] {
            let (level, quest_level) = (Area::Dungeon(depth), Area::Quest(quest));
            let there = LoadingPicture::between(level, quest_level, Arrival::Entrance);
            let back = LoadingPicture::between(quest_level, level, Arrival::BackFrom(quest));
            assert_eq!((there, back), (picture, picture), "{quest:?}");
        }
    }
}
