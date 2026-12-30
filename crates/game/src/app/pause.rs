//! The part of [`App`] for when the game stands still: the menu over the
//! game, the options and the pause.

use d1_audio::{Channel, MAX_VOLUME};
use d1_core::world::Area;
use d1_ui::game_menu::{Choice, GameMenuEvent, GameMenuKey, Values};
use d1_ui::{GameMenu, Menu, view_corner};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use crate::input::Action;
use crate::keys;

use super::interlude::Job;
use super::keeping::cannot_save;
use super::{App, apply_window_mode};

impl App {
    /// Opens the menu over the game, which stands still meanwhile.
    pub(super) fn open_game_menu(&mut self) {
        self.paused = false;
        self.game_menu = Some(GameMenu::in_game(&self.menu_values()));
        self.input.release_all();
    }

    /// Starts or ends a pause. Others don't wait for one player.
    pub(super) fn toggle_pause(&mut self) {
        self.paused = !self.paused && !self.dead && self.party.is_none();
    }

    /// True while the game doesn't go on.
    pub(super) fn stands_still(&self) -> bool {
        self.menu_in_front() && self.party.is_none()
    }

    /// True while the menu over the game, or the pause, gets every key.
    pub(super) fn menu_in_front(&self) -> bool {
        self.game_menu.is_some() || self.paused
    }

    /// The world is shown in red: the game is paused or the hero is dead
    /// (but not in town).
    pub(super) fn shown_red(&self) -> bool {
        (self.paused || self.dead) && self.world.area != Area::Town
    }

    /// What the menu shows.
    pub(super) fn menu_values(&self) -> Values {
        let volume = |channel| {
            let audio = self.audio.as_ref()?;
            Some(f32::from(audio.volume(channel)) / f32::from(MAX_VOLUME))
        };
        let s = &self.settings;
        let times = |scale: Option<f32>| match scale {
            Some(scale) => format!("{scale}X"),
            None => "AUTO".to_string(),
        };
        Values {
            can_restart: self.party.as_ref().map(|_| self.dead),
            classic: self.classic.is_some(),
            can_save: self.options.saves.is_some()
                && self.party.is_none()
                && self.world.can_be_saved()
                && !self.not_saved_here(),
            can_load: self.save_file.is_some(),
            music: volume(Channel::Music),
            sound: volume(Channel::Effects),
            voices: volume(Channel::Voices),
            footsteps: self.play.footsteps,
            echo: self.play.echo,
            animations: self.play.animations,
            monster_life: self.play.monster_life,
            friend_life: self.play.friend_life,
            exp_text: self.play.exp_text,
            compare_items: self.play.compare_items,
            move_windows: self.play.move_windows,
            talk_marks: self.play.talk_marks,
            speedrun_clock: self.play.speedrun_clock,
            plain_names: self.play.plain_names,
            pause_away: self.play.pause_away,
            unique_sound: self.play.unique_sound,
            auto_gold: self.play.auto_gold,
            exp_bar: self.play.exp_bar,
            fast_town: self.play.fast_town,
            belt_refill: self.play.belt_refill,
            discord: self.play.discord,
            keys: (keys::listed().into_iter().zip(keys::names(&self.play.keys)))
                .map(|((action, name), key)| match action {
                    Action::ToggleHeroStats if self.classic.is_some() => Default::default(),
                    _ => (name, key),
                })
                .collect(),
            show_fps: s.show_fps,
            gamma: s.gamma,
            smooth_light: s.smooth_light,
            light_strength: s.light_strength,
            glow: s.glow,
            light_colors: s.light_colors,
            flicker: s.flicker,
            dark_corners: s.dark_corners,
            sparks: s.sparks,
            blood: s.blood,
            speed: self.play.speed,
            window: s.window_name().to_string(),
            view: s.view_name().to_string(),
            vsync: s.vsync,
            fps_limit: s.fps_cap.map_or("OFF".to_string(), |cap| cap.to_string()),
            ui_size: times(s.ui_scale),
            zoom: times(s.world_zoom.map(|zoom| zoom as f32)),
        }
    }

    /// Gives the open menu, or the pause, a key that went down.
    pub(super) fn use_game_menu_key(
        &mut self,
        key: KeyCode,
        text: Option<&str>,
        repeat: bool,
        event_loop: &ActiveEventLoop,
    ) {
        let Some(menu) = &mut self.game_menu else {
            let pause = self.input.action_of(key) == Some(Action::Pause);
            let ends = pause || key == KeyCode::Escape;
            if ends && !repeat {
                self.paused = false;
            }
            return;
        };
        if let Some(row) = menu.waits_for_key() {
            let name = keys::name_of(key, text);
            if repeat || name.is_none() && key != KeyCode::Escape {
                return; // can't be chosen: still waiting
            }
            menu.stop_waiting();
            if let (Some(name), Some((action, _))) = (name, keys::listed().get(row)) {
                keys::change(&mut self.play.keys, *action, key, name);
                self.input.set_keys(&self.play.keys);
            }
            self.menu_sound("menu_select");
            return;
        }
        let key = match key {
            KeyCode::ArrowUp => GameMenuKey::Up,
            KeyCode::ArrowDown => GameMenuKey::Down,
            KeyCode::ArrowLeft => GameMenuKey::Left,
            KeyCode::ArrowRight => GameMenuKey::Right,
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => GameMenuKey::Enter,
            KeyCode::Escape if !repeat => GameMenuKey::Escape,
            _ => return,
        };
        let mut menu = menu.clone();
        let values = self.menu_values();
        let event = menu.key(key, &values);
        self.game_menu = Some(menu);
        self.handle_game_menu_event(event, event_loop);
    }

    /// Gives the open menu what the mouse did since the last frame. `main`:
    /// it is the options of the main menu.
    pub(super) fn use_game_menu_mouse(&mut self, main: bool, event_loop: &ActiveEventLoop) {
        let clicked = self.input.take_click();
        self.input.take_right_click();
        let held = self.input.left_held();
        let (Some(menu), Some(g)) = (&mut self.game_menu, &self.graphics) else {
            return;
        };
        let screen = g.gpu.size();
        let frame = if main {
            self.settings.menu_frame(screen)
        } else {
            self.settings.ui_frame(screen)
        };
        let Some((x, y)) = self.input.cursor().map(|p| frame.point(p)) else {
            return;
        };
        let [left, top] = view_corner(frame.size);
        let at = (x - left, y - top);
        let mut menu = menu.clone();
        let values = self.menu_values();
        let event = if clicked {
            menu.click(at, &values, |size, text| g.fonts.of(size).width(text))
        } else if held {
            menu.drag(at.0, &values)
        } else {
            menu.release();
            menu.point(at, &values, |size, text| g.fonts.of(size).width(text));
            GameMenuEvent::Nothing
        };
        self.game_menu = Some(menu);
        self.handle_game_menu_event(event, event_loop);
    }

    fn handle_game_menu_event(&mut self, event: GameMenuEvent, event_loop: &ActiveEventLoop) {
        match event {
            GameMenuEvent::Nothing => return,
            GameMenuEvent::Moved => {}
            GameMenuEvent::Closed => self.close_game_menu(),
            GameMenuEvent::Chosen(choice) => self.choose(choice, true, event_loop),
            GameMenuEvent::ChosenBefore(choice) => self.choose(choice, false, event_loop),
            GameMenuEvent::Slid(choice, to) => self.slide(choice, to),
        }
        self.menu_sound("menu_move");
    }

    /// Takes the menu away; it fades.
    pub(super) fn hide_game_menu(&mut self) {
        if let Some(menu) = self.game_menu.take() {
            self.leaving.menu = Some(menu);
        }
    }

    pub(super) fn close_game_menu(&mut self) {
        self.hide_game_menu();
        self.save_settings();
        // The click that closed it doesn't walk.
        self.wait_release = true;
    }

    /// Does what `choice` says. For a setting with several possibilities:
    /// takes the next one, or the one before, if not `forward`.
    fn choose(&mut self, choice: Choice, forward: bool, event_loop: &ActiveEventLoop) {
        let s = &mut self.settings;
        match choice {
            Choice::SaveGame => {
                self.close_game_menu();
                let said = match self.save_game() {
                    Ok(()) => "GAME SAVED",
                    Err(e) => cannot_save(&e),
                };
                self.notice = Some((self.world.ticks(), said));
            }
            Choice::LoadGame => {
                self.close_game_menu();
                let picture = self.starting_picture(&Job::LoadAgain);
                self.load_behind(picture, Job::LoadAgain, event_loop);
            }
            Choice::Restart => {
                self.close_game_menu();
                self.revive(event_loop);
            }
            Choice::NewGame => {
                if self.save_on_leaving() {
                    let menu = self.menus(Menu::new_game);
                    self.leave_game(menu);
                }
            }
            Choice::Quit => {
                if self.save_on_leaving() {
                    event_loop.exit();
                }
            }
            Choice::Footsteps => self.play.footsteps = !self.play.footsteps,
            Choice::Echo => self.play.echo = !self.play.echo,
            Choice::Animations => self.play.animations = !self.play.animations,
            Choice::MonsterLife => self.play.monster_life = !self.play.monster_life,
            Choice::FriendLife => self.play.friend_life = !self.play.friend_life,
            Choice::ExpText => self.play.exp_text = !self.play.exp_text,
            Choice::CompareItems => self.play.compare_items = !self.play.compare_items,
            Choice::MoveWindows => self.play.move_windows = !self.play.move_windows,
            Choice::TalkMarks => self.play.talk_marks = !self.play.talk_marks,
            Choice::SpeedrunClock => self.play.speedrun_clock = !self.play.speedrun_clock,
            Choice::PlainNames => self.play.plain_names = !self.play.plain_names,
            Choice::PauseAway => self.play.pause_away = !self.play.pause_away,
            Choice::AutoGold => self.play.auto_gold = !self.play.auto_gold,
            Choice::ExpBar => self.play.exp_bar = !self.play.exp_bar,
            Choice::FastTown => self.play.fast_town = !self.play.fast_town,
            Choice::BeltRefill => self.play.belt_refill = !self.play.belt_refill,
            Choice::Discord => self.play.discord = !self.play.discord,
            Choice::ResetKeys => {
                self.play.keys.clear();
                self.input.set_keys(&[]);
            }
            Choice::UniqueSound => self.play.unique_sound = !self.play.unique_sound,
            Choice::ShowFps => s.show_fps = !s.show_fps,
            Choice::Light => s.smooth_light = !s.smooth_light,
            Choice::Flicker => s.flicker = !s.flicker,
            Choice::Sparks => s.sparks = !s.sparks,
            Choice::Blood => s.blood = !s.blood,
            Choice::Window => {
                s.step_window_mode(forward);
                if let Some(window) = self.graphics.as_ref().and_then(|g| g.window.as_ref()) {
                    apply_window_mode(window, &self.settings);
                }
            }
            Choice::View => s.step_view(forward),
            Choice::Vsync => {
                s.vsync = !s.vsync;
                if let Some(g) = &mut self.graphics {
                    g.gpu.set_vsync(self.settings.vsync);
                }
            }
            Choice::FpsLimit => s.step_fps_cap(forward),
            Choice::UiSize => s.step_ui_scale(forward),
            Choice::Zoom => s.step_world_zoom(forward),
            // The menu turns its pages itself, and sliders slide.
            Choice::Options
            | Choice::Key(_)
            | Choice::Music
            | Choice::Sound
            | Choice::Voices
            | Choice::Gamma
            | Choice::LightStrength
            | Choice::Glow
            | Choice::LightColors
            | Choice::DarkCorners
            | Choice::Speed => {}
        }
    }

    fn slide(&mut self, choice: Choice, to: f32) {
        let mut volume = |channels: &[Channel]| {
            if let Some(audio) = &mut self.audio {
                for &channel in channels {
                    audio.set_volume(channel, (to * f32::from(MAX_VOLUME)).round() as u8);
                }
            }
        };
        match choice {
            Choice::Music => volume(&[Channel::Music]),
            Choice::Sound => volume(&[Channel::Effects]),
            Choice::Voices => volume(&[Channel::Voices]),
            Choice::Gamma => {
                self.settings.gamma = to;
                self.reload_palette();
            }
            Choice::Speed => self.play.speed = to,
            Choice::LightStrength => self.settings.light_strength = to,
            Choice::Glow => self.settings.glow = to,
            Choice::LightColors => self.settings.light_colors = to,
            Choice::DarkCorners => self.settings.dark_corners = to,
            _ => {}
        }
    }

    /// Loads the area's palette again (it or the brightness changed).
    pub(super) fn reload_palette(&mut self) {
        if let Some(g) = &mut self.graphics
            && let Err(e) = g.reload_palette(&mut self.assets, &self.world, self.settings.gamma)
        {
            log::warn!("{e}");
        }
    }
}
