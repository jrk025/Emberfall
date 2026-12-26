//! Watches the game for the console: hits, deaths, drops, experience, gold
//! and quests, each told as a line. It only compares the world with how it
//! was a tick ago, so the game itself knows nothing of it.

use std::collections::HashMap;

use d1_core::character::POINT;
use d1_core::item::Item;
use d1_core::level::GridPos;
use d1_core::monster::MonsterId;
use d1_core::quest::{QuestId, Status};
use d1_core::world::{Area, World, WorldEvent};

/// How the world was when last looked at.
#[derive(Debug, Default)]
pub(super) struct Watch {
    area: Option<Area>,
    monsters: HashMap<MonsterId, i32>,
    items: HashMap<GridPos, String>,
    quests: Vec<Status>,
    life: i32,
    mana: i32,
    level: i32,
    exp: u32,
    gold: i32,
}

impl Watch {
    /// What has happened in `world` since the last look.
    pub(super) fn look(&mut self, world: &World) -> Vec<String> {
        let mut news = Vec::new();
        let hero = &world.player.stats;
        let items = (world.items.iter()).map(|f| (f.square, name_of(&f.item)));
        let items: HashMap<_, _> = items.collect();
        let quests = QuestId::ALL.map(|id| world.quests.status(id));
        let gold = hero.inventory.gold();
        // Nothing is news in another area, or on the first look.
        if self.area != Some(world.area) {
            self.area = Some(world.area);
            self.monsters = (world.monsters.iter())
                .map(|(id, m)| (id, m.life))
                .collect();
            (self.items, self.quests) = (items, quests.to_vec());
            (self.life, self.mana) = (hero.life, hero.mana);
            (self.level, self.exp, self.gold) = (hero.level, hero.exp, gold);
            return news;
        }

        for (id, m) in world.monsters.iter() {
            let Some(before) = self.monsters.get_mut(&id) else {
                self.monsters.insert(id, m.life);
                news.push(format!(
                    "{} appears at {},{}",
                    m.name(),
                    m.square.0,
                    m.square.1
                ));
                continue;
            };
            let lost = *before - m.life;
            if *before > 0 && !m.is_alive() {
                news.push(format!("{} dies", m.name()));
            } else if lost >= POINT {
                let (lost, left, all) = (lost / POINT, m.life / POINT, m.max_life / POINT);
                news.push(format!("{} -{lost} life ({left}/{all})", m.name()));
            } else if lost > 0 {
                continue; // told once it is a whole point
            }
            *before = m.life;
        }
        self.monsters
            .retain(|&id, _| world.monsters.get(id).is_some());

        for (at, name) in &items {
            if self.items.get(at) != Some(name) {
                news.push(format!("{name} on the ground at {},{}", at.0, at.1));
            }
        }
        for (at, name) in &self.items {
            if items.get(at) != Some(name) {
                news.push(format!("{name} taken from {},{}", at.0, at.1));
            }
        }
        self.items = items;

        for (what, before, now, most) in [
            ("life", &mut self.life, hero.life, hero.max_life),
            ("mana", &mut self.mana, hero.mana, hero.max_mana),
        ] {
            let change = now - *before;
            if change.abs() >= POINT {
                *before = now;
                let (change, now, most) = (change / POINT, now / POINT, most / POINT);
                news.push(format!("{} {change:+} {what} ({now}/{most})", hero.name));
            }
        }
        if hero.exp != self.exp {
            let more = i64::from(hero.exp) - i64::from(self.exp);
            news.push(format!("{} {more:+} experience ({})", hero.name, hero.exp));
            self.exp = hero.exp;
        }
        if hero.level != self.level {
            news.push(format!("{} is level {} now", hero.name, hero.level));
            self.level = hero.level;
        }
        if gold != self.gold {
            news.push(format!(
                "{} {:+} gold ({gold})",
                hero.name,
                gold - self.gold
            ));
            self.gold = gold;
        }
        for ((id, before), now) in QuestId::ALL.iter().zip(&mut self.quests).zip(quests) {
            if *before != now {
                news.push(format!("quest {}: {now:?}", id.data().name));
                *before = now;
            }
        }
        news
    }
}

/// What an item on the ground is called.
fn name_of(item: &Item) -> String {
    if item.is_gold() {
        format!("{} gold", item.value)
    } else {
        item.shown_name().to_string()
    }
}

/// What `event` is, for the console; nothing for those the watch tells
/// better, or that are only heard.
pub(super) fn told(event: &WorldEvent) -> Option<String> {
    Some(match event {
        WorldEvent::LevelUp | WorldEvent::PickedUp | WorldEvent::Sound(_) => return None,
        WorldEvent::Message(text) => (*text).to_lowercase(),
        WorldEvent::PlayerDied => "the hero is dead".into(),
        WorldEvent::NoRoom => "no room in the pack".into(),
        WorldEvent::ItemBroke => "an item broke".into(),
        other => format!("{other:?}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_happens_is_told_once() {
        let Some(mut app) = super::super::party::tests::app() else {
            return;
        };
        let mut watch = Watch::default();
        assert!(watch.look(&app.world).is_empty(), "the first look");
        let hero = &mut app.world.player.stats;
        hero.life -= 5 * POINT + 1;
        hero.add_exp(10);
        hero.inventory.add_gold(50);
        let here = app.world.player.square();
        let _ = app.world.drop_item(Item::gold(7), here);
        let news = watch.look(&app.world).join("\n");
        for part in [
            "-5 life",
            "+10 experience",
            "+50 gold",
            "7 gold on the ground",
        ] {
            assert!(news.contains(part), "{part} in {news}");
        }
        assert!(watch.look(&app.world).is_empty());
        app.world.items.clear();
        assert!(watch.look(&app.world)[0].starts_with("7 gold taken"));
    }
}
