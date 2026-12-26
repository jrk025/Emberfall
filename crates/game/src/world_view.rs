//! Draws the characters and things of the current area: heroes,
//! townspeople, monsters and bodies, objects, missiles, the name under the
//! mouse, and the area name after arriving.

use std::collections::HashMap;

use d1_assets::Assets;
use d1_core::character::{ArmorLook, Character, Class, ClassData, WeaponLook};
use d1_core::dungeon::Theme;
use d1_core::item_data::School;
use d1_core::level::{GRID_SIZE, GridPos, Level, pillar_center};
use d1_core::light_field::{Glow, Light};
use d1_core::math::Vec2;
use d1_core::monster::{Monster, anim};
use d1_core::monster_data::monster_kinds;
use d1_core::player::{Player, Pose};
use d1_core::quest::{QuestId, Status};
use d1_core::unique_data::uniques;
use d1_core::world::{Area, Pit, World};
use d1_render::{Gpu, RECOLORS, SpriteBatch, SpriteHandle, SpriteRenderer};
use d1_ui::{Fonts, TextColor};

use crate::level_view::{HELLFIRE_TOWN_FILES, LevelFiles, LevelSprites, Standing, TOWN_FILES};
use crate::missile_view::{self, MissileSprites};
use crate::sparks::{self, Flames};

/// Player stand, walk, hit and block frames are 96 pixels wide.
const PLAYER_WIDTH: u32 = 96;
/// Attack and death frames are wider: 128 pixels.
const PLAYER_WIDE: u32 = 128;
/// The Monk swings his staff wider.
const MONK_WIDE: u32 = 130;
/// How high over a monster's feet its life is shown at most.
const TALLEST: f32 = 84.0;
/// The town's palette.
const TOWN_PALETTE: &str = "levels\\towndata\\town.pal";
/// How long the area's name is shown after arriving, and how much of that it
/// fades in and out, in ticks.
const AREA_NAME_TICKS: f32 = 80.0;
const AREA_NAME_FADE_IN: f32 = 15.0;
const AREA_NAME_FADE_OUT: f32 = 25.0;

/// An animation: `groups[direction][frame]`.
pub type Groups = Vec<Vec<SpriteHandle>>;

/// Decodes a sprite file and adds all its frames to the atlas.
pub fn load_groups(
    assets: &mut Assets,
    renderer: &mut SpriteRenderer,
    gpu: &Gpu,
    name: &str,
    width: u32,
) -> Result<Groups, String> {
    let animation = assets
        .animation(name, Some(width))
        .map_err(|e| e.to_string())?;
    animation
        .groups
        .iter()
        .map(|group| {
            group
                .iter()
                .map(|image| {
                    renderer
                        .add_image(gpu, image)
                        .map_err(|e| format!("{name}: {e}"))
                })
                .collect()
        })
        .collect()
}

/// How the Warrior looks: his armor and what he holds. Each look has its
/// own folder of animations, `plrgfx\warrior\w<armor><weapon>\`.
pub type Look = (ArmorLook, WeaponLook);

/// A look of one of the classes.
pub type HeroLook = (Class, Look);

/// How `hero` looks now.
pub fn look_of(hero: &Character) -> HeroLook {
    let gear = &hero.gear;
    (hero.class.class, (gear.armor_look, gear.weapon_look))
}

/// The folder name of `look` for a class whose files start with `class`,
/// for example `wld` (a Warrior in light armor with sword and shield).
fn look_folder(class: char, (armor, weapon): Look) -> String {
    let a = match armor {
        ArmorLook::Light => 'l',
        ArmorLook::Medium => 'm',
        ArmorLook::Heavy => 'h',
    };
    let w = match weapon {
        WeaponLook::Unarmed => 'n',
        WeaponLook::UnarmedShield => 'u',
        WeaponLook::Sword => 's',
        WeaponLook::SwordShield => 'd',
        WeaponLook::Bow => 'b',
        WeaponLook::Axe => 'a',
        WeaponLook::Mace => 'm',
        WeaponLook::MaceShield => 'h',
        WeaponLook::Staff => 't',
    };
    format!("{class}{a}{w}")
}

/// How wide a hero's attack pictures are. The Warrior's bow ones are
/// narrower.
fn attack_width(class: Class, weapon: WeaponLook) -> u32 {
    match (class, weapon) {
        (Class::Warrior, WeaponLook::Bow) => PLAYER_WIDTH,
        (Class::Monk, _) => MONK_WIDE,
        _ => PLAYER_WIDE,
    }
}

/// How wide a hero's casting pictures are.
fn cast_width(class: Class) -> u32 {
    match class {
        Class::Sorcerer => PLAYER_WIDE,
        Class::Warrior | Class::Rogue => PLAYER_WIDTH,
        Class::Monk => 114,
    }
}

/// The player's animations for one look (relaxed in town, weapon raised in
/// the dungeon).
pub struct PlayerSprites {
    town_stand: Groups,
    town_walk: Groups,
    dungeon_stand: Groups,
    dungeon_walk: Groups,
    attack: Groups,
    hit: Groups,
    block: Groups,
    death: Groups,
    /// Casting: fire, lightning and magic spells (empty for a Warrior in
    /// town looks without them).
    cast: [Groups; 3],
}

impl PlayerSprites {
    /// Loads the hero's town, dungeon, fighting and casting animations for
    /// `look` into the atlas. Only looks with a shield have a block
    /// animation; death is drawn without weapons (only those files exist,
    /// the original does the same).
    pub fn load(
        assets: &mut Assets,
        renderer: &mut SpriteRenderer,
        gpu: &Gpu,
        class: &ClassData,
        look: Look,
    ) -> Result<PlayerSprites, String> {
        let letter = class.folder.chars().next().unwrap_or('w');
        let folder = look_folder(letter, look);
        let unarmed = look_folder(letter, (look.0, WeaponLook::Unarmed));
        let mut load = |folder: &str, anim: &str, width| {
            let name = format!("plrgfx\\{}\\{folder}\\{folder}{anim}.cl2", class.folder);
            load_groups(assets, renderer, gpu, &name, width)
        };
        let shield = matches!(
            look.1,
            WeaponLook::UnarmedShield | WeaponLook::SwordShield | WeaponLook::MaceShield
        );
        let monk = class.class == Class::Monk;
        // The Monk blocks with everything but an axe or a bow.
        let blocks = shield || monk && !matches!(look.1, WeaponLook::Axe | WeaponLook::Bow);
        let cast_width = cast_width(class.class);
        let (walk_width, hit_width, death_width) = match monk {
            true => (112, 98, 160),
            false => (PLAYER_WIDTH, PLAYER_WIDTH, PLAYER_WIDE),
        };
        Ok(PlayerSprites {
            town_stand: load(&folder, "st", walk_width)?,
            town_walk: load(&folder, "wl", walk_width)?,
            dungeon_stand: load(&folder, "as", walk_width)?,
            dungeon_walk: load(&folder, "aw", walk_width)?,
            attack: load(&folder, "at", attack_width(class.class, look.1))?,
            hit: load(&folder, "ht", hit_width)?,
            block: if blocks {
                load(&folder, "bl", hit_width)?
            } else {
                Vec::new()
            },
            death: load(&unarmed, "dt", death_width)?,
            // A missing file (none for some looks) just means no casting
            // picture.
            cast: [
                load(&folder, "fm", cast_width).unwrap_or_default(),
                load(&folder, "lm", cast_width).unwrap_or_default(),
                load(&folder, "qm", cast_width).unwrap_or_default(),
            ],
        })
    }
}

/// One monster type's six animations (see [`anim`]; empty if the type
/// has none) and the recolor table it is drawn with.
pub struct MonsterSprites {
    anims: [Groups; 6],
    recolor: u8,
}

impl MonsterSprites {
    /// The picture for animation `animation`, frame `frame`, facing group
    /// `group`. A missing animation falls back to standing (or walking, for
    /// types without a stand animation).
    fn pick(&self, animation: usize, group: usize, frame: u32) -> Option<SpriteHandle> {
        let groups = [animation, anim::STAND, anim::WALK]
            .into_iter()
            .map(|a| &self.anims[a])
            .find(|g| !g.is_empty())?;
        pick(groups, group, frame)
    }
}

/// Everything one area needs in the atlas: its level graphics, its
/// townspeople and its monsters. Replaced whenever the player changes area.
pub struct AreaSprites {
    /// The area's floors and walls.
    pub level: LevelSprites,
    /// One animation per townsperson (same order as the world's list).
    towners: Vec<Groups>,
    /// The monster types on this level, by type number.
    monsters: HashMap<usize, MonsterSprites>,
    /// The recolor table of each unique monster here, by unique number.
    unique_recolors: HashMap<u8, u8>,
    /// The frames of each object file used on this level, by file name.
    objects: HashMap<String, Vec<SpriteHandle>>,
    /// Where the pictures of those that give light burn.
    pub flames: Flames,
    /// The light of the Caves' lava, in the smooth light only (the original
    /// lights only the lava of the Nest and the Crypt): one small glow per
    /// pillar of it.
    pub lava_lights: Vec<Light>,
    /// Recolor tables the monsters here need: (table, TRN file).
    pub recolors: Recolors,
}

/// How far the light of one pillar of the Caves' lava reaches.
const LAVA_RADIUS: u8 = 3;

/// A glow on every pillar of `map` whose floor is lava in `sprites`.
fn lava_lights(map: &Level, sprites: &LevelSprites) -> Vec<Light> {
    if !sprites.has_lava() {
        return Vec::new();
    }
    let size = GRID_SIZE as i32;
    (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter(|&at| map.pillar(at).is_some_and(|p| sprites.is_lava(p)))
        .map(|(x, y)| Light {
            at: Vec2::new(x as f32, y as f32),
            radius: LAVA_RADIUS,
            glow: Glow::Ground,
        })
        .collect()
}

impl AreaSprites {
    /// Loads the area's level graphics, every townsperson and every monster
    /// type on it into the atlas. Recolored monster types get recolor
    /// tables from `first_recolor` on.
    pub fn load(
        assets: &mut Assets,
        world: &World,
        renderer: &mut SpriteRenderer,
        gpu: &Gpu,
        first_recolor: u32,
    ) -> Result<AreaSprites, String> {
        let files = match &world.dungeon {
            Some(dungeon) => LevelFiles::dungeon(dungeon.theme),
            None if world.quests.hellfire => HELLFIRE_TOWN_FILES,
            None => TOWN_FILES,
        };
        let palette = assets
            .palette(palette_name(world))
            .map_err(|e| e.to_string())?;
        let caves = matches!(&world.dungeon, Some(d) if d.theme == Theme::Caves);
        let burns = |index: u8| sparks::burns(palette.colors[usize::from(index)]);
        let is_lava = caves.then_some(&burns as &dyn Fn(u8) -> bool);
        let map = &world.map.level;
        let level = LevelSprites::load(assets, (files, is_lava), map, renderer, gpu)?;
        let flames = sparks::find_flames(assets, world, &palette);
        let lava_lights = lava_lights(map, &level);
        let (monsters, unique_recolors, recolors) =
            load_monsters(assets, world, renderer, gpu, first_recolor)?;
        // The three cows share one file: load each file only once.
        let mut loaded: Vec<(String, Groups)> = Vec::new();
        let mut towners = Vec::new();
        for t in &world.towners {
            let groups = match loaded.iter().find(|(name, _)| *name == t.data.sprite) {
                Some((_, groups)) => groups.clone(),
                None => {
                    let groups = load_groups(assets, renderer, gpu, &t.data.sprite, t.data.width)?;
                    loaded.push((t.data.sprite.clone(), groups.clone()));
                    groups
                }
            };
            towners.push(groups);
        }
        let mut objects = HashMap::new();
        for o in &world.objects {
            let data = o.data();
            if !objects.contains_key(&data.file) {
                let groups = load_groups(assets, renderer, gpu, &data.path(), data.width)?;
                let frames = groups.into_iter().next().unwrap_or_default();
                objects.insert(data.file.clone(), frames);
            }
        }
        Ok(AreaSprites {
            level,
            towners,
            monsters,
            unique_recolors,
            lava_lights,
            objects,
            flames,
            recolors,
        })
    }

    /// The sprites of monster type `kind` and the recolor table to draw
    /// it with (a unique monster's own colors, if `unique`).
    fn monster(&self, kind: usize, unique: Option<u8>) -> Option<(&MonsterSprites, u8)> {
        let sprites = self.monsters.get(&kind)?;
        let recolor = unique
            .and_then(|u| self.unique_recolors.get(&u).copied())
            .unwrap_or(sprites.recolor);
        Some((sprites, recolor))
    }

    /// How far the top of `monster`'s head is above its feet when it stands,
    /// whatever it does now. Raised swords and wings count only up to
    /// [`TALLEST`].
    pub fn height_of(&self, monster: &Monster) -> f32 {
        let sprites = self.monsters.get(&monster.kind);
        let standing = sprites.and_then(|s| s.pick(anim::STAND, 0, 0));
        standing.map_or(0.0, |sprite| {
            let feet = Vec2::new(0.0, 0.0);
            let top = top_left(feet, sprite)[1] + sprite.empty_rows() as f32;
            (-top).min(TALLEST)
        })
    }

    /// How high townsperson `index` stands over the ground.
    pub fn towner_height(&self, index: usize) -> f32 {
        let sprite = self.towners.get(index).and_then(|g| pick(g, 0, 0));
        sprite.map_or(0.0, |sprite| {
            let top = top_left(Vec2::new(0.0, 0.0), sprite)[1] + sprite.empty_rows() as f32;
            -top
        })
    }
}

/// Recolor tables to upload: each table's row in the palette texture and
/// the TRN file it comes from.
pub type Recolors = Vec<(u32, String)>;

/// What [`load_monsters`] gives: the sprites by type, the recolor table of
/// each unique monster, and the tables to upload.
type LoadedMonsters = (HashMap<usize, MonsterSprites>, HashMap<u8, u8>, Recolors);

/// Loads the animations of every monster type in `world` (living or
/// dead), giving each recolored type and each unique monster its own
/// recolor table.
fn load_monsters(
    assets: &mut Assets,
    world: &World,
    renderer: &mut SpriteRenderer,
    gpu: &Gpu,
    first_recolor: u32,
) -> Result<LoadedMonsters, String> {
    let mut kinds: Vec<usize> = world.monsters.iter().map(|(_, m)| m.kind).collect();
    kinds.extend(world.corpses.iter().map(|c| c.kind));
    // Skeletons can still climb out of barrels and sarcophagi.
    kinds.extend_from_slice(world.level_kinds());
    kinds.sort_unstable();
    kinds.dedup();
    let mut sprites = HashMap::new();
    let mut recolors = Vec::new();
    let mut next_row = first_recolor;
    for kind in kinds {
        let data = &monster_kinds()[kind];
        let recolor = match data.recolor_file() {
            Some(trn) if next_row < RECOLORS => {
                recolors.push((next_row, trn));
                next_row += 1;
                (next_row - 1) as u8
            }
            Some(_) => {
                log::warn!("out of recolor tables; {} keeps its colors", data.name);
                0
            }
            None => 0,
        };
        let mut anims: [Groups; 6] = Default::default();
        for (index, animation) in data.animations().into_iter().enumerate() {
            if animation.is_some() {
                let file = data.sprite_file(index);
                anims[index] = load_groups(assets, renderer, gpu, &file, data.width)?;
            }
        }
        sprites.insert(kind, MonsterSprites { anims, recolor });
    }
    // Unique monsters (alive or dead) have their own colors.
    let mut unique_list: Vec<u8> = world.monsters.values().filter_map(|m| m.unique).collect();
    unique_list.extend(world.corpses.iter().filter_map(|c| c.unique));
    unique_list.sort_unstable();
    unique_list.dedup();
    let mut unique_recolors = HashMap::new();
    for unique in unique_list {
        if next_row >= RECOLORS {
            log::warn!("out of recolor tables; unique monsters keep their type's colors");
            break;
        }
        let trn = uniques()[usize::from(unique)].recolor_file();
        recolors.push((next_row, trn));
        unique_recolors.insert(unique, next_row as u8);
        next_row += 1;
    }
    Ok((sprites, unique_recolors, recolors))
}

/// The palette file the area is drawn with.
pub fn palette_name(world: &World) -> &'static str {
    if let Area::Quest(q) = world.area {
        let clean = world.quests.status(QuestId::PoisonedWater) == Status::Done;
        return q.palette(clean);
    }
    match &world.dungeon {
        Some(dungeon) => dungeon.theme.files().palettes[dungeon.palette],
        None => TOWN_PALETTE,
    }
}

/// Where to put a sprite whose feet are at `feet`: centered, with its
/// bottom edge 16 pixels below the feet (the floor diamond's bottom corner).
pub fn top_left(feet: Vec2, sprite: SpriteHandle) -> [f32; 2] {
    let (w, h) = sprite.size();
    [feet.x - w as f32 / 2.0, feet.y + 16.0 - h as f32]
}

/// Picks frame `frame` of group `group`. The frame number wraps around, so
/// short animations simply loop.
fn pick(groups: &Groups, group: usize, frame: u32) -> Option<SpriteHandle> {
    let frames = groups.get(group % groups.len().max(1))?;
    frames.get(frame as usize % frames.len().max(1)).copied()
}

/// Adds bodies, heroes (pictures from `sprites_of`), townspeople, monsters
/// and arrows to this frame's list of standing things. Bodies go first, so
/// they lie under the others. `lit` tells where light falls.
pub fn collect<'a>(
    visible: &mut Vec<Standing>,
    world: &World,
    sprites_of: impl Fn(&Character) -> &'a PlayerSprites,
    area: &AreaSprites,
    missiles: &MissileSprites,
    lit: impl Fn(GridPos) -> bool,
    alpha: f32,
) {
    collect_objects(visible, world, area, &lit);
    collect_corpses(visible, world, area, &lit);
    let in_town = world.area == Area::Town;
    for (id, hero) in world.heroes() {
        let own = id == world.hero_id();
        if own || in_town || world.vision.is_visible(hero.square()) {
            collect_hero(
                visible,
                hero,
                sprites_of(&hero.stats),
                (in_town, own),
                alpha,
            );
        }
    }
    for (t, groups) in world.towners.iter().zip(&area.towners) {
        let group = if t.data.directional {
            t.data.facing.sprite_group()
        } else {
            0
        };
        if let Some(sprite) = pick(groups, group, t.frame()) {
            visible.push(Standing {
                pillar: t.data.square,
                pos: top_left(pillar_center(t.data.square), sprite),
                sprite,
                recolor: 0,
                full_light: false,
            });
        }
    }
    collect_monsters(visible, world, area, alpha);
    missile_view::collect(visible, world, missiles, alpha);
}

/// One hero. The player's `own` is never darkened.
fn collect_hero(
    visible: &mut Vec<Standing>,
    player: &Player,
    p: &PlayerSprites,
    (in_town, own): (bool, bool),
    alpha: f32,
) {
    let (groups, frame) = match (player.pose_at(alpha), in_town) {
        (Pose::Stand(f), true) => (&p.town_stand, f),
        (Pose::Walk(f), true) => (&p.town_walk, f),
        (Pose::Stand(f), false) => (&p.dungeon_stand, f),
        (Pose::Walk(f), false) => (&p.dungeon_walk, f),
        (Pose::Attack(f), _) => (&p.attack, f),
        (Pose::Hit(f), _) => (&p.hit, f),
        (Pose::Block(f), _) if !p.block.is_empty() => (&p.block, f),
        (Pose::Block(_), true) => (&p.town_stand, 0),
        (Pose::Block(_), false) => (&p.dungeon_stand, 0),
        (Pose::Death(f), _) => (&p.death, f),
        (Pose::Cast(f, school), _) => {
            let index = match school {
                School::Fire => 0,
                School::Lightning => 1,
                School::Magic => 2,
            };
            match &p.cast[index] {
                groups if !groups.is_empty() => (groups, f),
                _ if in_town => (&p.town_stand, 0),
                _ => (&p.dungeon_stand, 0),
            }
        }
    };
    if let Some(sprite) = pick(groups, player.facing().sprite_group(), frame) {
        visible.push(Standing {
            pillar: player.draw_square(),
            pos: top_left(player.interpolated_position(alpha), sprite),
            sprite,
            recolor: 0,
            full_light: own,
        });
    }
}

/// The dungeon objects on squares that are lit or that the player has seen
/// (they stay where they are, like the walls). In town, where all is known, every one.
fn collect_objects(
    visible: &mut Vec<Standing>,
    world: &World,
    area: &AreaSprites,
    lit: impl Fn(GridPos) -> bool,
) {
    let town = world.area == Area::Town;
    for o in &world.objects {
        let seen =
            world.vision.is_explored(o.square) || world.sees_object(o.square) || lit(o.square);
        if !town && !seen {
            continue;
        }
        let Some(frames) = area.objects.get(&o.data().file) else {
            continue;
        };
        let index = (o.frame as usize).saturating_sub(1);
        let Some(&sprite) = frames.get(index.min(frames.len().saturating_sub(1))) else {
            continue;
        };
        visible.push(Standing {
            pillar: o.square,
            pos: top_left(pillar_center(o.square), sprite),
            sprite,
            recolor: 0,
            full_light: false,
        });
    }
}

/// The bodies that are lit or in sight: each type's last death frame.
fn collect_corpses(
    visible: &mut Vec<Standing>,
    world: &World,
    area: &AreaSprites,
    lit: impl Fn(GridPos) -> bool,
) {
    for corpse in &world.corpses {
        if !world.vision.is_visible(corpse.square) && !lit(corpse.square) {
            continue;
        }
        let Some((sprites, recolor)) = area.monster(corpse.kind, corpse.unique) else {
            continue;
        };
        let last = monster_kinds()[corpse.kind]
            .death
            .map_or(0, |a| a.frames.saturating_sub(1));
        let group = corpse.facing.sprite_group();
        if let Some(sprite) = sprites.pick(anim::DEATH, group, last) {
            visible.push(Standing {
                pillar: corpse.square,
                pos: top_left(pillar_center(corpse.square), sprite),
                sprite,
                recolor,
                full_light: false,
            });
        }
    }
}

/// True if the player can see either square `m` takes up.
fn in_sight(world: &World, m: &Monster) -> bool {
    m.squares().iter().any(|&p| world.vision.is_visible(p))
}

/// True if `m` is drawn: the player can see it and it doesn't hide.
pub fn is_seen(world: &World, m: &Monster) -> bool {
    !m.hidden && in_sight(world, m)
}

/// The monsters the player can see (hidden ones aren't drawn).
fn collect_monsters(visible: &mut Vec<Standing>, world: &World, area: &AreaSprites, alpha: f32) {
    for (_, m) in world.monsters.iter() {
        if !is_seen(world, m) {
            continue;
        }
        let Some((sprites, recolor)) = area.monster(m.kind, m.unique) else {
            continue;
        };
        let pose = m.pose();
        if let Some(sprite) = sprites.pick(pose.animation, m.facing.sprite_group(), pose.frame) {
            visible.push(Standing {
                pillar: m.draw_square(),
                pos: top_left(m.interpolated_position(alpha), sprite),
                sprite,
                recolor,
                full_light: false,
            });
        }
    }
}

/// How strongly the area's name shows `ticks` after arriving: from 0 (not at
/// all) to 1.
fn area_name_strength(ticks: f32) -> f32 {
    let fading_in = ticks / AREA_NAME_FADE_IN;
    let fading_out = (AREA_NAME_TICKS - ticks) / AREA_NAME_FADE_OUT;
    fading_in.min(fading_out).clamp(0.0, 1.0)
}

/// Adds the area name (just after arriving; `alpha` is the progress to the
/// next tick) and a short notice to the UI batch. `ui_size` is the screen
/// size in UI units (pixels / UI scale).
pub fn build_ui(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (world, alpha): (&World, f32),
    notice: Option<&str>,
    ui_size: (f32, f32),
) {
    let center = ui_size.0 / 2.0;
    let strength = area_name_strength(world.ticks() as f32 + alpha);
    if strength > 0.0 {
        let at = [center, ui_size.1 / 4.0];
        let name = world.area.name();
        fonts
            .big
            .draw_fading(batch, &name, at, TextColor::Gold, strength);
    }
    if let Some(text) = notice {
        let at = [center, ui_size.1 / 3.0];
        fonts.small.draw_centered(batch, text, at, TextColor::White);
    }
    // Top left: the monster life bar is at the top middle, the FPS at the right.
    if let Some(pit) = world.pit {
        fonts
            .small
            .draw(batch, &pit_status(pit), [12.0, 12.0], TextColor::Gold);
    }
    let orb = d1_ui::ControlPanel::new(ui_size).life_orb_top();
    draw_rested(batch, fonts, (world, alpha), orb);
}

/// What is left of Ogden's boost, on a small framed plate just above the life
/// orb (`orb`: the middle of its top edge): the time, and a slim bar that
/// empties. In the last minute the text breathes softly.
fn draw_rested(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (world, alpha): (&World, f32),
    orb: [f32; 2],
) {
    const EDGE: [u8; 4] = [104, 82, 44, 255];
    const BRIGHT: [u8; 4] = [196, 160, 88, 255];
    let left = world.player.stats.rested_ticks;
    if left == 0 {
        return;
    }
    let text = rested_line(left);
    let font = &fonts.small;
    let text_width = font.width(&text);
    let strength = if left <= 60 * 20 {
        let t = (world.ticks() as f32 + alpha) / 12.0;
        0.6 + 0.4 * t.sin().abs()
    } else {
        1.0
    };
    // The plate: dark glass, a thin gold edge, brighter gold corners.
    let (w, h) = (
        (text_width + 16.0).round(),
        (font.line_height() + 13.0).round(),
    );
    let (x, y) = ((orb[0] - w / 2.0).round(), (orb[1] - 6.0 - h).round());
    batch.rect([x, y], [w, h], [10, 8, 6, 200]);
    batch.rect([x, y], [w, 1.0], EDGE);
    batch.rect([x, y + h - 1.0], [w, 1.0], EDGE);
    batch.rect([x, y], [1.0, h], EDGE);
    batch.rect([x + w - 1.0, y], [1.0, h], EDGE);
    for (cx, cy) in [
        (x, y),
        (x + w - 2.0, y),
        (x, y + h - 2.0),
        (x + w - 2.0, y + h - 2.0),
    ] {
        batch.rect([cx, cy], [2.0, 2.0], BRIGHT);
    }
    font.draw_fading(batch, &text, [orb[0], y + 4.0], TextColor::Gold, strength);
    // The bar under the text, as wide as the text.
    let bar = [(orb[0] - text_width / 2.0).round(), y + h - 6.0];
    let full = left as f32 / d1_core::rest::BOOST_TICKS as f32;
    batch.rect(bar, [text_width, 2.0], [0, 0, 0, 180]);
    let gold = (200.0 * strength) as u8;
    let filled = (text_width * full).max(1.0).round();
    batch.rect(bar, [filled, 2.0], [BRIGHT[0], BRIGHT[1], BRIGHT[2], gold]);
}

/// "WELL RESTED 9:42": what is left of Ogden's boost, `ticks` long.
fn rested_line(ticks: u32) -> String {
    let seconds = ticks.div_ceil(20);
    format!("WELL RESTED  {}:{:02}", seconds / 60, seconds % 60)
}

/// The line at the top in the pit: the wave, or how long the rest lasts.
pub fn pit_status(pit: Pit) -> String {
    let (wave, seconds) = (pit.wave, pit.seconds_left());
    match pit.rest {
        0 => format!("WAVE {wave}"),
        _ if wave == 0 => format!("THE FIRST WAVE COMES IN {seconds}"),
        _ if pit.passage_open() => format!("WAVE {wave} BEATEN. THE WAY OUT IS OPEN: {seconds}"),
        _ => format!("WAVE {wave} BEATEN. THE NEXT COMES IN {seconds}"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_pit_line_tells_the_wave_and_the_rest() {
        let line = |wave, rest| pit_status(Pit { wave, rest });
        assert_eq!(line(0, 160), "THE FIRST WAVE COMES IN 8");
        assert_eq!(line(3, 0), "WAVE 3");
        assert_eq!(line(3, 21), "WAVE 3 BEATEN. THE NEXT COMES IN 2");
        assert_eq!(line(10, 600), "WAVE 10 BEATEN. THE WAY OUT IS OPEN: 30");
    }

    #[test]
    fn the_area_name_fades_in_and_out() {
        assert_eq!(area_name_strength(0.0), 0.0);
        assert_eq!(area_name_strength(40.0), 1.0);
        assert_eq!(area_name_strength(AREA_NAME_TICKS), 0.0);
        assert_eq!(area_name_strength(5000.0), 0.0);
        let steps: Vec<f32> = (0..=80).map(|t| area_name_strength(t as f32)).collect();
        assert!(steps[..=40].is_sorted(), "{steps:?}");
        assert!(steps[40..].iter().rev().is_sorted(), "{steps:?}");
    }

    /// Every hero in every outfit: the attack and casting pictures decode
    /// with the widths we give them. Skipped without the game data.
    #[test]
    fn hero_pictures_have_the_right_widths() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let Ok(mut assets) = Assets::open(&dir) else {
            eprintln!("skipping: assets/DIABDAT.MPQ not found");
            return;
        };
        let weapons = [
            WeaponLook::Unarmed,
            WeaponLook::UnarmedShield,
            WeaponLook::Sword,
            WeaponLook::SwordShield,
            WeaponLook::Bow,
            WeaponLook::Axe,
            WeaponLook::Mace,
            WeaponLook::MaceShield,
            WeaponLook::Staff,
        ];
        let armors = [ArmorLook::Light, ArmorLook::Medium, ArmorLook::Heavy];
        for class in [Class::Warrior, Class::Rogue, Class::Sorcerer] {
            let data = class.data();
            let letter = data.folder.chars().next().unwrap();
            let looks = armors.iter().flat_map(|&a| weapons.map(|w| (a, w)));
            for look in looks {
                let folder = look_folder(letter, look);
                let mut check = |anim: &str, width, needed: bool| {
                    let name = format!("plrgfx\\{}\\{folder}\\{folder}{anim}.cl2", data.folder);
                    if !needed && assets.read(&name).is_err() {
                        return;
                    }
                    if let Err(e) = assets.animation(&name, Some(width)) {
                        panic!("{e}");
                    }
                };
                check("at", attack_width(class, look.1), true);
                for anim in ["fm", "lm", "qm"] {
                    check(anim, cast_width(class), false);
                }
            }
        }
    }

    #[test]
    fn the_rested_time_reads_as_minutes_and_seconds() {
        assert_eq!(
            rested_line(d1_core::rest::BOOST_TICKS),
            "WELL RESTED  10:00"
        );
        assert_eq!(rested_line(59 * 20 + 1), "WELL RESTED  1:00");
        assert_eq!(rested_line(1), "WELL RESTED  0:01");
    }
}
