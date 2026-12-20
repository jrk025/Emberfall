//! # d1-core
//!
//! The game logic: world, entities, combat, items, spells, AI, quests and
//! dungeon generation.
//!
//! This crate must stay **headless**: no graphics, window or audio code, so
//! everything can run and be tested without a screen.

pub mod arena;
pub mod automap;
pub mod bounty;
pub mod character;
pub mod combat;
pub mod difficulty;
pub mod direction;
pub mod dungeon;
pub mod floor;
pub mod inventory;
pub mod item;
pub mod item_data;
pub mod level;
pub mod light;
pub mod light_field;
pub mod loading;
pub mod lucky;
pub mod math;
pub mod missile;
pub mod monster;
pub mod monster_ai;
pub mod monster_data;
pub mod object;
pub mod object_data;
pub mod origin;
pub mod original;
pub mod path;
pub mod player;
pub mod quest;
pub mod quest_level;
pub mod rest;
pub mod rng;
pub mod rules;
pub mod sandbox;
pub mod save;
pub mod shop;
pub mod shrine;
pub mod sound;
pub mod spawn;
pub mod speech;
pub mod spell;
pub mod stash;
pub mod talk;
pub mod time;
pub mod town;
pub mod towners;
pub mod unique_data;
pub mod world;
