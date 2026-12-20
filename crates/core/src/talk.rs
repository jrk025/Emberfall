//! What the townspeople talk about (see `docs/mechanics/dialogue.md`):
//! their greetings, their gossip and what each of them knows about each
//! quest. What happens when the hero walks up to one of them (quest
//! events and rewards) is in `World::talk_with`.

use crate::quest::{QuestId, Quests, Status, mushroom};
use crate::rng::Rng;
use crate::save::names;
use crate::speech::{HeroLine, LineId};

/// A townsperson, as far as talking goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // the names say it
pub enum Townsperson {
    Griswold,
    Pepin,
    WoundedMan,
    Ogden,
    Cain,
    Farnham,
    Adria,
    Gillian,
    Wirt,
    Cow,
    /// The farmer of Hellfire's Tristram.
    Lester,
    /// The zombie in the graveyard who leads into the pit (our own).
    GraveKeeper,
}

impl Townsperson {
    /// The townsperson behind a name from `data/towners.ron`.
    pub fn of(name: &str) -> Option<Townsperson> {
        Some(match name.split_whitespace().next()? {
            "Griswold" => Townsperson::Griswold,
            "Pepin" => Townsperson::Pepin,
            "Wounded" | "Slain" => Townsperson::WoundedMan,
            "Ogden" => Townsperson::Ogden,
            "Cain" => Townsperson::Cain,
            "Farnham" => Townsperson::Farnham,
            "Adria" => Townsperson::Adria,
            "Gillian" => Townsperson::Gillian,
            "Wirt" => Townsperson::Wirt,
            "Cow" => Townsperson::Cow,
            "Lester" => Townsperson::Lester,
            "Grave" => Townsperson::GraveKeeper,
            _ => return None,
        })
    }

    /// Their first name, for "Talk to ...".
    pub fn first_name(self) -> &'static str {
        match self {
            Townsperson::Griswold => "Griswold",
            Townsperson::Pepin => "Pepin",
            Townsperson::WoundedMan => "the wounded man",
            Townsperson::Ogden => "Ogden",
            Townsperson::Cain => "Cain",
            Townsperson::Farnham => "Farnham",
            Townsperson::Adria => "Adria",
            Townsperson::Gillian => "Gillian",
            Townsperson::Wirt => "Wirt",
            Townsperson::Cow => "the cow",
            Townsperson::Lester => "Lester",
            Townsperson::GraveKeeper => "the grave keeper",
        }
    }

    /// The line they greet the hero with before their menu opens (only
    /// heard). The wounded man and the cows have no menu.
    pub fn greeting(self) -> Option<&'static str> {
        Some(match self {
            Townsperson::Griswold => "griswold1",
            Townsperson::Pepin => "pepin1",
            Townsperson::Ogden => "ogden1",
            Townsperson::Cain => "story1",
            Townsperson::Farnham => "farnham1",
            Townsperson::Adria => "adria1",
            Townsperson::Gillian => "gillian1",
            Townsperson::Wirt => "wirt1",
            // (The grave keeper has no voice: his menu opens at once.)
            Townsperson::WoundedMan
            | Townsperson::Cow
            | Townsperson::Lester
            | Townsperson::GraveKeeper => return None,
        })
    }

    /// The lines of gossip they pick from.
    pub fn gossip(self) -> &'static [&'static str] {
        match self {
            Townsperson::Griswold => &[
                "griswold2",
                "griswold3",
                "griswold4",
                "griswold5",
                "griswold6",
                "griswold7",
                "griswold8",
                "griswold9",
                "griswold10",
                "griswold12",
                "griswold13",
            ],
            Townsperson::Pepin => &[
                "pepin2", "pepin3", "pepin4", "pepin5", "pepin6", "pepin7", "pepin9", "pepin10",
                "pepin11",
            ],
            Townsperson::Ogden => &[
                "ogden2", "ogden3", "ogden4", "ogden5", "ogden6", "ogden8", "ogden9", "ogden10",
            ],
            Townsperson::Cain => &[
                "story2", "story3", "story4", "story5", "story6", "story7", "story9", "story10",
                "story11",
            ],
            Townsperson::Farnham => &[
                "farnham2",
                "farnham3",
                "farnham4",
                "farnham5",
                "farnham6",
                "farnham8",
                "farnham9",
                "farnham10",
                "farnham11",
                "farnham12",
                "farnham13",
            ],
            Townsperson::Adria => &[
                "adria2", "adria3", "adria4", "adria5", "adria6", "adria7", "adria8", "adria9",
                "adria10", "adria12", "adria13",
            ],
            Townsperson::Gillian => &[
                "gillian2",
                "gillian3",
                "gillian4",
                "gillian5",
                "gillian6",
                "gillian7",
                "gillian9",
                "gillian10",
            ],
            Townsperson::Wirt => &[
                "wirt2", "wirt3", "wirt4", "wirt5", "wirt6", "wirt7", "wirt8", "wirt9", "wirt11",
                "wirt12",
            ],
            Townsperson::WoundedMan
            | Townsperson::Cow
            | Townsperson::Lester
            | Townsperson::GraveKeeper => &[],
        }
    }

    /// What they say about `quest` when asked, if anything. The Black
    /// Mushroom's lines change as the hero brings things back and forth.
    pub fn about(self, quest: QuestId, quests: &Quests) -> Option<&'static str> {
        use QuestId as Q;
        use Townsperson as T;
        let step = quests.get(Q::BlackMushroom).step;
        let line = match (self, quest) {
            (_, Q::Gharbad | Q::Zhar) | (T::Lester | T::GraveKeeper, _) => return None,
            (who, Q::GraveMatters) => match who {
                T::Griswold => "grave2",
                T::Pepin => "grave3",
                T::Ogden => "grave5",
                T::Cain => "grave6",
                T::Farnham => "grave7",
                T::Adria => "grave1",
                T::Gillian => "grave8",
                T::Wirt => "grave9",
                T::WoundedMan | T::Cow | T::Lester | T::GraveKeeper => return None,
            },
            // Nobody in town knows about Hellfire's others.
            (
                _,
                Q::FarmersOrchard
                | Q::LittleGirl
                | Q::WanderingTrader
                | Q::Defiler
                | Q::NaKrul
                | Q::Cornerstone
                | Q::Jersey,
            ) => return None,
            (T::Cain, Q::Diablo) => "vile3",
            (_, Q::Diablo) => return None,
            (T::Pepin, Q::BlackMushroom) => {
                return (mushroom::MUSHROOM_GIVEN..mushroom::BRAIN_GIVEN)
                    .contains(&step)
                    .then_some("mush3");
            }
            (T::Adria, Q::BlackMushroom) => {
                return (step < mushroom::MUSHROOM_GIVEN).then_some("mush9");
            }
            (T::Griswold, q) => [
                "infra6", "mush6", "", "", "veil5", "", "butch5", "banner6", "blind5", "blood5",
                "anvil6", "warlrd5", "king7", "poison7", "bone5", "vile9",
            ][q as usize],
            (T::Pepin, q) => [
                "infra3", "", "", "", "veil3", "", "butch3", "banner4", "blind3", "blood3",
                "anvil3", "warlrd3", "king5", "poison4", "bone3", "vile7",
            ][q as usize],
            (T::Ogden, q) => [
                "infra2", "mush2", "", "", "veil2", "", "butch2", "", "blind2", "blood2", "anvil2",
                "warlrd2", "king3", "poison2", "bone2", "vile4",
            ][q as usize],
            (T::Cain, q) => [
                "infra1", "mush1", "", "", "veil1", "", "butch1", "banner1", "blind1", "blood1",
                "anvil1", "warlrd1", "king1", "poison1", "bone1", "vile2",
            ][q as usize],
            (T::Farnham, q) => [
                "infra8", "mush7", "", "", "veil6", "", "butch6", "banner7", "blind6", "blood6",
                "anvil8", "warlrd6", "king8", "poison8", "bone6", "vile10",
            ][q as usize],
            (T::Adria, q) => [
                "infra9", "", "", "", "veil7", "", "butch7", "banner8", "blind7", "blood7",
                "anvil9", "warlrd7", "king9", "poison9", "bone7", "vile11",
            ][q as usize],
            (T::Gillian, q) => [
                "infra4", "mush5", "", "", "veil4", "", "butch4", "banner5", "blind4", "blood4",
                "anvil4", "warlrd4", "king6", "poison6", "bone4", "vile8",
            ][q as usize],
            (T::Wirt, q) => [
                "infra10", "mush13", "", "", "veil8", "", "butch8", "banner9", "blind8", "blood8",
                "anvil10", "warlrd8", "king10", "poison10", "bone8", "vile12",
            ][q as usize],
            (T::WoundedMan | T::Cow, _) => return None,
        };
        (!line.is_empty()).then_some(line)
    }

    /// The quests they can be asked about now: each one under way and in
    /// the log that they know something about, in the table's order.
    pub fn topics(self, quests: &Quests) -> Vec<(QuestId, &'static str)> {
        QuestId::ALL
            .into_iter()
            .filter(|&q| quests.status(q) == Status::Active && quests.get(q).in_log)
            .filter_map(|q| Some((q, self.about(q, quests)?)))
            .collect()
    }

    /// A random piece of gossip.
    pub fn random_gossip(self, rng: &mut Rng) -> Option<&'static str> {
        let pool = self.gossip();
        (!pool.is_empty()).then(|| pool[rng.below(pool.len() as u32) as usize])
    }
}

/// What happens when the hero talks to a townsperson.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Talk {
    /// They tell the hero something about a quest (shown and heard);
    /// nothing else follows.
    Says(#[serde(with = "names::line")] LineId),
    /// They greet the hero (only heard) and their menu opens.
    Menu(#[serde(with = "names::line")] LineId),
    /// The hero answers instead (the wounded man after his story, a cow
    /// clicked too often).
    Hero(HeroLine),
    /// A cow moos (this sound); sometimes the hero has something to say
    /// about it.
    Moo(#[serde(with = "names::line")] LineId, Option<HeroLine>),
    /// Nothing happens (the wounded man once the Butcher is dead).
    Nothing,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::speech;

    const EVERYONE: [Townsperson; 10] = [
        Townsperson::Griswold,
        Townsperson::Pepin,
        Townsperson::WoundedMan,
        Townsperson::Ogden,
        Townsperson::Cain,
        Townsperson::Farnham,
        Townsperson::Adria,
        Townsperson::Gillian,
        Townsperson::Wirt,
        Townsperson::Cow,
    ];

    #[test]
    fn every_line_named_here_is_in_the_table_and_spoken_by_them() {
        let quests = Quests::every();
        for who in EVERYONE {
            let name = match who {
                Townsperson::WoundedMan => "Wounded Townsman",
                _ => who.first_name(),
            };
            for id in who.gossip().iter().chain(who.greeting().as_ref()) {
                assert_eq!(speech(id).speaker, name, "{id}");
            }
            for q in QuestId::ALL {
                if let Some(id) = who.about(q, &quests) {
                    assert_eq!(speech(id).speaker, name, "{id}");
                    assert!(speech(id).scroll, "{id}");
                }
            }
        }
        for name in ["Griswold the Blacksmith", "Wounded Townsman", "Cow"] {
            assert!(Townsperson::of(name).is_some());
        }
    }

    #[test]
    fn topics_follow_the_quest_log() {
        let mut quests = Quests::every();
        assert!(Townsperson::Cain.topics(&quests).is_empty());
        quests.start(QuestId::Butcher);
        quests.start(QuestId::BlackMushroom);
        quests.start(QuestId::Gharbad);
        let cain = Townsperson::Cain.topics(&quests);
        assert_eq!(
            cain,
            vec![
                (QuestId::BlackMushroom, "mush1"),
                (QuestId::Butcher, "butch1")
            ]
        );
        // Pepin only talks about the mushroom once Adria has it.
        assert_eq!(Townsperson::Pepin.topics(&quests).len(), 1);
        quests.get_mut(QuestId::BlackMushroom).step = mushroom::MUSHROOM_GIVEN;
        assert_eq!(Townsperson::Pepin.topics(&quests).len(), 2);
        assert_eq!(Townsperson::Adria.topics(&quests).len(), 1);
        quests.finish(QuestId::Butcher);
        assert_eq!(Townsperson::Cain.topics(&quests).len(), 1);
    }
}
