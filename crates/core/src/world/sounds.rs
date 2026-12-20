//! The sounds the world makes (see `docs/mechanics/sound.md`): each one is
//! queued with where it happened, and the game takes them every frame.

use super::{Area, World};
use crate::dungeon::Theme;
use crate::level::GridPos;
use crate::missile::{Kind, Missile};
use crate::monster::MonsterId;
use crate::sound::{Heard, MonsterSound, Music, monster_file, pick, sound_tables};
use crate::spell::Spell;

/// The sounds a missile makes when it appears and when it hits something
/// (most whole spells' sounds are in `data/sounds.ron` instead).
fn missile_sounds(kind: Kind) -> [Option<&'static str>; 2] {
    match kind {
        Kind::Firebolt | Kind::Fireball => [Some("fbolt1"), Some("firimp2")],
        Kind::HolyBolt => [Some("holybolt"), Some("elecimp1")],
        Kind::ChargedBolt { .. } => [Some("cbolt"), None],
        Kind::Lightning { thin: false } | Kind::LightningWall => [Some("lning1"), None],
        Kind::FireWall => [Some("wallloop"), None],
        Kind::Flash => [Some("nova"), None],
        Kind::Acid => [Some("acid"), None],
        Kind::AcidPuddle => [Some("puddle"), None],
        Kind::BoneSpirit => [Some("bonesp"), Some("bsimpct")],
        Kind::Flare(_) => [None, Some("firimp2")],
        Kind::BloodStar => [Some("blodstar"), Some("blsimpt")],
        Kind::RedPortal => [Some("sentinel"), None],
        _ => [None, None],
    }
}

/// The sound of using (or breaking) an object of kind `id` from
/// `data/objects.ron` (doors make theirs as they move).
fn object_sound(id: &str) -> Option<&'static str> {
    Some(match id {
        "small_chest" | "chest" | "large_chest" | "sign_chest" | "mushroom_patch" | "stash" => {
            "chest"
        }
        "lever" | "crypt_lever" | "flame_lever" | "skull_lever" => "lever",
        id if id.starts_with("crucified_skeleton") => "lever",
        "sarcophagus" | "crypt_sarcophagus" => "sarcophagus",
        "barrel" => "barrel",
        "explosive_barrel" => "barrel_fire",
        "pod" => "pod",
        "explosive_pod" => "pod_fire",
        "urn" => "urn",
        "explosive_urn" => "urn_fire",
        "shrine_left" | "shrine_right" => "shrine",
        "goat_shrine" => "gshrine",
        "cauldron" => "caldron",
        "blood_fountain" | "purifying_spring" | "murky_pool" | "fountain_of_tears" => "fountain",
        "pedestal_of_blood" => "puddle",
        id if id.contains("book") || id.contains("tome") => "invscrol",
        _ => return None,
    })
}

impl World {
    /// Takes the sounds made since the last call, oldest first.
    pub fn take_sounds(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.sounds)
    }

    /// The music that goes with this area.
    pub fn music(&self) -> Music {
        match self.area {
            Area::Town => Music::Town,
            Area::Dungeon(depth) => Music::Theme(Theme::of_depth(depth)),
            Area::Quest(level) => Music::Theme(level.theme()),
            Area::Pit => Music::Theme(Theme::Cathedral),
        }
    }

    /// The hero's footsteps and weapon swings this tick.
    pub(crate) fn hero_body_sounds(&mut self) {
        let at = Some(self.player.square());
        if self.player.footfall() {
            self.hear("walk", at);
        }
        if self.player.swing_whooshes() {
            self.hear("swing", at);
        }
        if self.player.cast_starts()
            && let Some((spell, _)) = self.pending_cast
            && let Some(id) = sound_tables().spell_cast(&spell.data().id)
        {
            self.hear(id, at);
        }
    }

    /// Spell `spell` went off: the sound of what it does, for spells
    /// whose missiles make none.
    pub(crate) fn spell_sound(&mut self, spell: Spell) {
        if let Some(id) = sound_tables().spell_effect(&spell.data().id) {
            self.hear(id, Some(self.player.square()));
        }
    }

    /// Object `index` was used or broken: its sound.
    pub(crate) fn object_sound(&mut self, index: usize) {
        let object = &self.objects[index];
        if let Some(id) = object_sound(&object.data().id) {
            let at = Some(object.square);
            self.hear(id, at);
        }
    }

    /// The sounds of missile `m` appearing (`end` false) or hitting
    /// something and ending (`end` true).
    pub(crate) fn missile_sound(&mut self, m: &Missile, end: bool) {
        if let Some(id) = missile_sounds(m.kind)[usize::from(end)] {
            self.hear(id, Some(m.square));
        }
    }

    /// Effect `id` (from `data/sounds.ron`) happens at `at`; `None`: it
    /// isn't in the world (heard in the middle at full loudness).
    pub(crate) fn hear(&mut self, id: &str, at: Option<GridPos>) {
        let Some(effect) = sound_tables().effect(id) else {
            debug_assert!(false, "no sound {id}");
            return;
        };
        if let Some(file) = pick(&effect.files, &mut self.sound_rng) {
            self.sounds.push(Heard {
                file: file.to_string(),
                at,
                once: false,
            });
        }
    }

    /// The hero's class sound `id` ("hurt", "death"), from the hero.
    pub(crate) fn hear_hero(&mut self, id: &str) {
        let Some(sound) = sound_tables().hero_sound(id) else {
            debug_assert!(false, "no hero sound {id}");
            return;
        };
        let files = sound.files(self.player.stats.class.class);
        if let Some(file) = pick(files, &mut self.sound_rng) {
            self.sounds.push(Heard {
                file: file.to_string(),
                at: Some(self.player.square()),
                once: true,
            });
        }
    }

    /// Monster `id` makes its `sound` (types without a special sound
    /// stay quiet for [`MonsterSound::Special`]).
    pub(crate) fn hear_monster(&mut self, id: MonsterId, sound: MonsterSound) {
        let Some(monster) = self.monsters.get(id) else {
            return;
        };
        let data = monster.data();
        if sound == MonsterSound::Special && !data.special_sound {
            return;
        }
        let variant = 1 + self.sound_rng.below(2) as u8;
        let file = monster_file(&data.sounds, sound, variant);
        let at = Some(monster.future_square());
        self.sounds.push(Heard {
            file,
            at,
            once: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::monster::Monster;
    use crate::quest_level::QuestLevel;
    use crate::rng::Rng;
    use d1_formats::PillarFlags;

    fn town() -> World {
        World::town(Level::filled(0, vec![PillarFlags(0)]), vec![], (10, 10), 7)
    }

    #[test]
    fn each_area_has_its_music() {
        let mut world = town();
        assert_eq!(world.music(), Music::Town);
        world.area = Area::Dungeon(7);
        assert_eq!(world.music(), Music::Theme(Theme::Catacombs));
        world.area = Area::Quest(QuestLevel::SkeletonKing);
        assert_eq!(world.music(), Music::Theme(Theme::Cathedral));
        world.area = Area::Quest(QuestLevel::Lazarus);
        // The Unholy Altar is built from Cathedral tiles, so it plays theirs.
        assert_eq!(world.music(), Music::Theme(Theme::Cathedral));
        world.area = Area::Quest(QuestLevel::PoisonedWater);
        assert_eq!(world.music(), Music::Theme(Theme::Caves));
    }

    #[test]
    fn sounds_queue_until_taken() {
        let mut world = town();
        let hero = world.player.square();
        world.hear("chest", Some((3, 4)));
        world.hear_hero("hurt");
        let heard = world.take_sounds();
        assert_eq!(heard.len(), 2);
        assert_eq!(heard[0].file, "sfx\\items\\chest.wav");
        assert_eq!(heard[0].at, Some((3, 4)));
        assert!(!heard[0].once);
        assert!(heard[1].file.starts_with("sfx\\warrior\\"));
        assert_eq!(heard[1].at, Some(hero));
        assert!(heard[1].once);
        assert!(world.take_sounds().is_empty());
    }

    #[test]
    fn a_dying_monster_screams_where_it_falls() {
        let mut world = town();
        let kind = crate::monster_data::kind_index("zombie").unwrap();
        let zombie = world.add(Monster::spawn(kind, (14, 12), &mut Rng::new(1)));
        world.kill_monster(zombie, true);
        let heard = world.take_sounds();
        let death = heard
            .iter()
            .find(|h| h.file.starts_with("monsters\\zombie\\zombied"));
        let death = death.expect("the zombie's death sound");
        assert_eq!(death.at, Some((14, 12)));
        assert!(death.once);
    }

    #[test]
    fn the_butcher_speaks_when_he_sees_the_hero() {
        let mut world = town();
        world.area = Area::Dungeon(2);
        let kind = crate::monster_data::kind_index("the_butcher").unwrap();
        let mut butcher = Monster::spawn(kind, (14, 10), &mut Rng::new(1));
        butcher.make_unique(crate::unique_data::unique_index("the_butcher").unwrap());
        let id = world.add(butcher);
        world.player.stats.life = 10_000 * crate::character::POINT;
        world.player.stats.max_life = world.player.stats.life;
        let words = "sfx\\monsters\\butcher.wav";
        let heard = listen(&mut world, 100);
        let said: Vec<_> = heard.iter().filter(|h| h.file == words).collect();
        assert_eq!(said.len(), 1, "once, not again and again");
        assert_eq!(said[0].at, None, "as loud wherever he is");
        // Having given up on the hero, he says it when he sees him again.
        world.monsters.get_mut(id).unwrap().alert = 0;
        assert_eq!(count(&listen(&mut world, 100), words), 1);
        // Others have no such words.
        let mut world = town();
        let kind = crate::monster_data::kind_index("zombie").unwrap();
        world.add(Monster::spawn(kind, (14, 10), &mut Rng::new(1)));
        assert_eq!(count(&listen(&mut world, 100), words), 0);
    }

    #[test]
    fn the_dead_are_counted_by_type() {
        let mut world = town();
        let spawn = |id: &str, x| {
            let kind = crate::monster_data::kind_index(id).unwrap();
            Monster::spawn(kind, (x, 20), &mut Rng::new(1))
        };
        let first = world.add(spawn("zombie", 14));
        let second = world.add(spawn("zombie", 16));
        let other = world.add(spawn("the_butcher", 18));
        for id in [first, second, other] {
            world.kill_monster(id, true);
        }
        let kills = &world.player.stats.kills;
        assert_eq!((kills.of("zombie"), kills.of("the_butcher")), (2, 1));
        assert_eq!(kills.of("ghoul"), 0);
    }

    /// The files heard in `ticks` ticks.
    fn listen(world: &mut World, ticks: usize) -> Vec<Heard> {
        let mut heard = Vec::new();
        for _ in 0..ticks {
            world.tick();
            heard.extend(world.take_sounds());
        }
        heard
    }

    fn count(heard: &[Heard], prefix: &str) -> usize {
        heard.iter().filter(|h| h.file.starts_with(prefix)).count()
    }

    #[test]
    fn footsteps_sound_in_town_and_dungeon() {
        for area in [Area::Town, Area::Dungeon(1)] {
            let mut world = town();
            world.area = area;
            world.walk_to((14, 10));
            // Four steps, two footfalls each.
            let heard = listen(&mut world, 40);
            assert_eq!(count(&heard, "sfx\\misc\\walk"), 8, "{area:?}");
        }
    }

    #[test]
    fn swings_bows_and_monsters_are_heard() {
        let mut world = town();
        world.area = Area::Dungeon(1);
        let kind = crate::monster_data::kind_index("zombie").unwrap();
        let zombie = world.add(Monster::spawn(kind, (11, 10), &mut Rng::new(1)));
        world.monsters.get_mut(zombie).unwrap().life = 1000 * crate::character::POINT;
        world.attack(zombie);
        let heard = listen(&mut world, 30);
        let swing = heard
            .iter()
            .position(|h| h.file.starts_with("sfx\\misc\\swing"));
        assert!(swing.is_some(), "{heard:?}");
        assert!(count(&heard, "monsters\\zombie\\zombiea") >= 1, "{heard:?}");
        // A hit that doesn't kill makes it groan.
        world.hurt_monster(zombie, crate::character::POINT);
        let heard = world.take_sounds();
        assert_eq!(count(&heard, "monsters\\zombie\\zombieh"), 1, "{heard:?}");

        let mut world = town();
        world.area = Area::Dungeon(1);
        world.player.stats.gear.weapon_look = crate::character::WeaponLook::Bow;
        world.attack_toward((15, 10));
        let heard = listen(&mut world, 30);
        assert_eq!(count(&heard, "sfx\\misc\\bfire"), 1, "{heard:?}");
        assert_eq!(count(&heard, "sfx\\misc\\swing"), 0, "{heard:?}");
    }
}
