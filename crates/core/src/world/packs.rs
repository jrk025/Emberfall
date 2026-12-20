//! Unique monsters and their packs (see `docs/mechanics/uniques.md`): a
//! leashed pack stays near its unique, and the unique and its pack tell
//! each other where the hero is.

use super::World;
use crate::monster::{Monster, MonsterId, distance};
use crate::monster_ai::{Leash, line_clear};
use crate::unique_data::Pack;

impl World {
    /// Before a pack member thinks: if its leader knows more recently where
    /// the hero is, it learns that and heads for the leader.
    pub(super) fn follow_the_leader(&self, m: &mut Monster) {
        if m.separated {
            return;
        }
        let Some(leader) = m.leader.and_then(|id| self.monsters.get(id)) else {
            return;
        };
        if leader.alert > m.alert {
            m.last_seen = leader.square;
            m.alert = leader.alert - 1;
        }
    }

    /// How monster `id`'s pack limits its steps this tick.
    pub(super) fn leash(&self, id: MonsterId, m: &Monster) -> Leash {
        if let Some(leader) = m.leader.and_then(|l| self.monsters.get(l))
            && !m.separated
        {
            return Leash::Member {
                leader: leader.future_square(),
            };
        }
        if m.unique_data().is_some_and(|u| u.pack == Pack::Leashed) {
            let pack: Vec<_> = self
                .monsters
                .values()
                .filter(|o| o.leader == Some(id) && !o.separated && o.is_alive())
                .map(|o| o.square)
                .collect();
            if !pack.is_empty() {
                return Leash::Leader { pack };
            }
        }
        Leash::Free
    }

    /// After pack member `id` acted: it loses its leader when a wall comes
    /// between them, and rejoins once it sees the leader again within 3
    /// squares. While with the pack, the leader learns from it where the
    /// hero is.
    pub(super) fn keep_with_pack(&mut self, id: MonsterId) {
        let Some(&m) = self.monsters.get(id) else {
            return;
        };
        let Some(leader_id) = m.leader else {
            return;
        };
        let Some(&leader) = self.monsters.get(leader_id).filter(|l| l.is_alive()) else {
            if let Some(m) = self.monsters.get_mut(id) {
                m.leader = None;
            }
            return;
        };
        let level = &self.map.level;
        let to = leader.future_square();
        let in_sight = line_clear(m.square, to, |p| !level.flags(p).solid());
        let separated = if in_sight {
            m.separated && distance(m.square, to) >= 4
        } else {
            true
        };
        if let Some(m) = self.monsters.get_mut(id) {
            m.separated = separated;
        }
        if !separated
            && m.alert > leader.alert
            && let Some(leader) = self.monsters.get_mut(leader_id)
        {
            leader.last_seen = m.square;
            leader.alert = m.alert - 1;
        }
    }

    /// Unique `id` died: its pack is on its own now.
    pub(super) fn release_pack(&mut self, id: MonsterId) {
        for m in self.monsters.values_mut() {
            if m.leader == Some(id) {
                m.leader = None;
                m.separated = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::POINT;
    use crate::item_data::ItemKind;
    use crate::level::{GridPos, Level};
    use crate::rng::Rng;
    use crate::towners::TownerData;
    use crate::unique_data::{unique_index, uniques};
    use crate::world::Area;
    use d1_formats::PillarFlags;

    /// Open floor on dungeon level `depth`, the hero on (10, 10).
    fn floor(depth: u8) -> World {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::<TownerData>::new(), (10, 10), 3);
        world.area = Area::Dungeon(depth);
        world
    }

    /// Puts unique monster `id` on `square`.
    fn unique(world: &mut World, id: &str, square: GridPos) -> MonsterId {
        let u = unique_index(id).unwrap();
        let mut m = Monster::spawn(uniques()[u].kind_index(), square, &mut Rng::new(1));
        m.make_unique(u);
        world.add(m)
    }

    #[test]
    fn our_own_uniques_drop_only_on_torment_and_inferno() {
        use crate::difficulty::Difficulty;
        use crate::item_data::item_tables;
        for (difficulty, wanted) in [
            (Difficulty::Hell, 0),
            (Difficulty::Torment, 8),
            (Difficulty::Inferno, 8),
        ] {
            let mut world = floor(12);
            world.quests.difficulty = difficulty;
            for _ in 0..300 {
                let id = unique(&mut world, "bonehead_keenaxe", (20, 20));
                world.kill_monster(id, true);
                world.items.retain(|f| f.item.unique.is_some());
            }
            let tables = item_tables();
            let ours: std::collections::HashSet<usize> = world
                .items
                .iter()
                .filter_map(|f| f.item.unique.filter(|&u| tables.uniques[u].ember))
                .collect();
            // Each only once, and in time all eight of them.
            assert_eq!(ours.len(), wanted, "{difficulty:?}");
            let all = world
                .items
                .iter()
                .filter(|f| f.item.unique.is_some_and(|u| tables.uniques[u].ember));
            assert_eq!(all.count(), wanted, "{difficulty:?}: none twice");
        }
    }

    #[test]
    fn a_unique_has_its_own_values() {
        let mut world = floor(2);
        let id = unique(&mut world, "bonehead_keenaxe", (20, 20));
        let m = world.monsters.get(id).unwrap();
        let plain = Monster::spawn(m.kind, (0, 0), &mut Rng::new(1));
        assert_eq!(m.name(), "Bonehead Keenaxe");
        assert_eq!(plain.name(), "Corpse Axe");
        assert_eq!(m.max_life, 91 * POINT / 2, "half of 91 in single player");
        assert_eq!(m.level(), 4, "twice its dungeon level");
        assert_eq!(m.exp(), 2 * plain.exp());
        assert_eq!(m.attack().to_hit, 100);
        assert_eq!(m.attack().damage, (4, 10));
        assert_eq!(m.attack().frame, plain.attack().frame, "same animation");
        assert_eq!(m.resists().magic, crate::monster_data::Resistance::Immune);
        assert_eq!(m.light_radius(), 3);
    }

    #[test]
    fn monsters_are_stronger_in_harder_games() {
        use crate::difficulty::Difficulty;
        let keenaxe = unique_index("bonehead_keenaxe").unwrap();
        let kind = uniques()[keenaxe].kind_index();
        let plain = Monster::spawn(kind, (20, 20), &mut Rng::new(1));
        for (difficulty, times, more) in [
            (Difficulty::Nightmare, 3, 100),
            (Difficulty::Hell, 4, 200),
            (Difficulty::Inferno, 6, 400),
        ] {
            let mut world = floor(2);
            world.quests.difficulty = difficulty;
            let boss = unique(&mut world, "bonehead_keenaxe", (20, 20));
            let boss = *world.monsters.get(boss).unwrap();
            assert_eq!(boss.max_life, times * 91 * POINT / 2 + more * POINT);
            assert_eq!(boss.life, boss.max_life);
            assert_eq!(boss.level(), 4 + difficulty.levels());
            assert_eq!(boss.exp(), 2 * difficulty.exp(plain.exp()));
            assert_eq!(
                boss.attack().to_hit,
                difficulty.attack(plain.attack()).to_hit - plain.attack().to_hit + 100
            );
            // Those of a pack have twice the life, its extra part included.
            let mut member = plain;
            member.join_pack(&boss);
            let member = world.add(member);
            let life = 2 * (times * plain.max_life + more * POINT);
            assert_eq!(world.monsters.get(member).unwrap().max_life, life);
            // For several heroes only the rest doubles.
            world.play_with_several();
            let life = 2 * (2 * times * plain.max_life + more * POINT);
            assert_eq!(world.monsters.get(member).unwrap().max_life, life);
            // The kind's other resistances count on Hell.
            let one = world.add(plain);
            let resists = world.monsters.get(one).unwrap().resists();
            let data = plain.data();
            let on_hell = difficulty >= Difficulty::Hell;
            assert_eq!(
                resists,
                if on_hell {
                    data.hell_resists
                } else {
                    data.resists
                }
            );
        }
    }

    #[test]
    fn a_unique_always_drops_an_item_and_never_gold() {
        for seed in 0..20 {
            let mut world = floor(2);
            world.rng = Rng::new(seed);
            let id = unique(&mut world, "bonehead_keenaxe", (20, 20));
            world.kill_monster(id, true);
            assert_eq!(world.items.len(), 1, "seed {seed}");
            let item = &world.items[0].item;
            assert!(
                !matches!(item.data().kind, ItemKind::Gold | ItemKind::Misc)
                    || item.data().misc == Some(crate::item_data::Misc::Book),
                "seed {seed}: {:?}",
                item.data().kind
            );
        }
    }

    #[test]
    fn a_leashed_pack_stays_with_its_unique() {
        let mut world = floor(2);
        let leader = unique(&mut world, "bonehead_keenaxe", (40, 40));
        let kind = world.monsters.get(leader).unwrap().kind;
        let mut pack = Vec::new();
        for (i, square) in [(41, 40), (40, 41), (39, 40), (40, 39)]
            .into_iter()
            .enumerate()
        {
            let mut m = Monster::spawn(kind, square, &mut Rng::new(i as u64));
            m.join_pack(world.monsters.get(leader).unwrap());
            m.leader = Some(leader);
            pack.push(world.add(m));
        }
        // The pack spots the hero; the unique learns of it from them.
        for &id in &pack {
            let m = world.monsters.get_mut(id).unwrap();
            m.alert = 200;
            m.last_seen = (10, 10);
        }
        let start = world.monsters.get(leader).unwrap().square;
        for _ in 0..60 {
            world.tick();
            let at = world.monsters.get(leader).unwrap().future_square();
            for &id in &pack {
                let m = world.monsters.get(id).unwrap();
                assert!(!m.separated);
                assert!(distance(m.square, at) <= 4, "{:?} vs {at:?}", m.square);
            }
        }
        let leader_now = world.monsters.get(leader).unwrap();
        assert!(leader_now.alert > 0, "the unique heard from its pack");
        assert_ne!(leader_now.square, start, "and went after the hero");
        // With the unique dead, the pack is on its own.
        world.kill_monster(leader, true);
        for &id in &pack {
            assert_eq!(world.monsters.get(id).unwrap().leader, None);
        }
    }

    #[test]
    fn a_member_behind_a_wall_is_separated_until_it_comes_back() {
        // Pillar 1 is a wall.
        let mut flags = vec![PillarFlags(0); 600];
        flags[1] = PillarFlags(1);
        let level = Level::filled(13, flags);
        let mut world = World::town(level, Vec::<TownerData>::new(), (10, 10), 3);
        world.area = Area::Dungeon(2);
        let leader = unique(&mut world, "bonehead_keenaxe", (40, 40));
        let kind = world.monsters.get(leader).unwrap().kind;
        let mut m = Monster::spawn(kind, (44, 40), &mut Rng::new(3));
        m.leader = Some(leader);
        let member = world.add(m);
        world.keep_with_pack(member);
        assert!(!world.monsters.get(member).unwrap().separated, "in sight");
        // A wall comes between them.
        world.map.level.set_pillar((42, 40), 1);
        world.keep_with_pack(member);
        let m = *world.monsters.get(member).unwrap();
        assert!(m.separated);
        assert_eq!(world.leash(member, &m), Leash::Free, "it goes its own way");
        // Back in sight but 4 squares away: still on its own; at 3, back.
        world.map.level.set_pillar((42, 40), 13);
        world.keep_with_pack(member);
        assert!(world.monsters.get(member).unwrap().separated);
        world.monsters.get_mut(member).unwrap().square = (43, 40);
        world.keep_with_pack(member);
        assert!(!world.monsters.get(member).unwrap().separated);
    }
}
