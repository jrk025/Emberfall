//! The part of [`App`] for full-screen interludes: loading screens (see
//! `docs/mechanics/cutscenes.md`) and the movies of `cinema.rs`. The game
//! is paused meanwhile; any key, click or gamepad button skips them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use d1_assets::Animation;
use d1_core::character::Class;
use d1_core::difficulty::Difficulty;
use d1_core::loading::LoadingPicture;
use d1_core::world::{Area, Arrival};
use d1_formats::Palette;
use d1_net::Place;
use d1_render::{Shade, View};
use d1_ui::menu::HeroChoice;
use winit::event_loop::ActiveEventLoop;

use super::App;
use super::party::Entering;

/// How long a loading picture takes to appear, and to go away again.
const FADE: f32 = 0.2;
/// When its bar is full, at the earliest. Our levels load much faster.
const FULL: f32 = 0.9;
/// How long the game takes to appear after a loading screen.
const GAME_FADE: Duration = Duration::from_millis(300);
/// One frame counts for at most this long, so that the time the loading
/// itself takes doesn't make the picture jump.
const LONGEST_FRAME: f32 = 0.05;
/// The size of the original's view, which the pictures fill.
const VIEW: [f32; 2] = [640.0, 480.0];

/// Work that is done while a loading screen is up.
pub(super) enum Job {
    /// The hero goes to another area.
    Travel(Area, Arrival),
    /// A new game with a new hero of this class and name; `true`: a
    /// hardcore one.
    NewHero(Class, String, Difficulty, bool),
    /// On with the game saved in this file.
    Saved(String),
    /// A new game with the hero saved in this file.
    StartOver(String, Difficulty),
    /// Back to the hero's last save.
    LoadAgain,
    /// A game for others to join, with this hero.
    Host(HeroChoice, Difficulty),
    /// Into another's game.
    Enter(Box<Entering>),
    /// To where the host says the hero has gone.
    Follow(Box<Place>),
    /// The host's dead hero begins again in town.
    Revive,
}

/// The times of a loading screen: it appears, the work is done, the bar
/// fills up, it goes away.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Times {
    /// Seconds since it began.
    clock: f32,
    /// The work is done.
    done: bool,
    /// The player doesn't want to wait.
    skipped: bool,
}

impl Times {
    fn advance(&mut self, seconds: f32) {
        self.clock += seconds.min(LONGEST_FRAME);
        if !self.done {
            // The picture stays until the work is done.
            self.clock = self.clock.min(FULL);
        } else if self.skipped {
            self.clock = self.clock.max(FULL);
        }
    }

    /// The picture is fully there: time for the work.
    fn is_up(&self) -> bool {
        self.clock >= FADE
    }

    /// How bright the picture is, 0 to 1.
    fn light(&self) -> f32 {
        let (since_start, to_end) = (self.clock / FADE, (FULL + FADE - self.clock) / FADE);
        since_start.min(to_end).clamp(0.0, 1.0)
    }

    /// How far the bar is, 0 to 1.
    fn progress(&self) -> f32 {
        (self.clock / FULL).min(1.0)
    }

    fn is_over(&self) -> bool {
        self.clock >= FULL + FADE
    }
}

/// A loading screen.
pub(super) struct Loading {
    picture: LoadingPicture,
    image: Arc<Animation>,
    palette: Arc<Palette>,
    job: Option<Job>,
    times: Times,
}

impl App {
    /// Does `job` behind the loading screen `picture`, or at once if the
    /// player doesn't want to see any.
    pub(super) fn load_behind(
        &mut self,
        picture: LoadingPicture,
        job: Job,
        event_loop: &ActiveEventLoop,
    ) {
        // Measuring and the autopilot don't wait for pictures.
        let wanted = self.play.loading_screens
            && self.benchmark.is_none()
            && !self.descend
            && self.graphics.is_some();
        if !wanted {
            self.do_job(job, event_loop);
            return;
        }
        let file = picture.file();
        let image = self.assets.animation(&format!("{file}.cel"), Some(640));
        let palette = self.assets.palette(&format!("{file}.pal"));
        match (image, palette) {
            (Ok(image), Ok(palette)) => {
                self.loading = Some(Loading {
                    picture,
                    image,
                    palette,
                    job: Some(job),
                    times: Times::default(),
                });
            }
            (Err(e), _) | (_, Err(e)) => {
                log::warn!("no loading screen: {e}");
                self.do_job(job, event_loop);
            }
        }
    }

    /// The picture for a game that `job` begins or loads: that of the area
    /// the hero is in then (for a saved game, as its file says).
    pub(super) fn starting_picture(&self, job: &Job) -> LoadingPicture {
        let saved = |file: &str| match self.read_hero(file) {
            Ok(super::heroes::Kept::Game(game)) => game.area,
            _ => Area::Town,
        };
        let area = match job {
            Job::Saved(file) => saved(file),
            Job::LoadAgain => self.save_file.as_deref().map_or(self.world.area, saved),
            Job::NewHero(..) | Job::StartOver(..) | Job::Host(..) => self.options.area,
            _ => Area::Town,
        };
        LoadingPicture::starting_in(area)
    }

    /// Does the work of a loading screen. False if it failed: then there is
    /// nothing to wait for, and the player is told.
    fn do_job(&mut self, job: Job, event_loop: &ActiveEventLoop) -> bool {
        let done = match job {
            Job::Travel(area, arrival) => self.change_area(area, arrival),
            Job::NewHero(class, name, difficulty, hardcore) => {
                self.start_game(class, name, difficulty, hardcore)
            }
            Job::Follow(place) => self.follow_to(*place),
            Job::Revive => self.revive_host(),
            Job::Saved(file) => return self.play_saved(file, App::load_hero_file),
            Job::StartOver(file, difficulty) => {
                return self.play_saved(file, |app, file| app.start_over(file, difficulty));
            }
            Job::Host(hero, difficulty) => return self.host_game(hero, difficulty),
            Job::Enter(entering) => return self.enter_game(*entering),
            Job::LoadAgain => {
                if let Err(e) = self.load_game() {
                    log::error!("{e}");
                    let said = "THE SAVED GAME CANNOT BE READ";
                    self.notice = Some((self.world.ticks(), said));
                    return false;
                }
                return true;
            }
        };
        match done {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
                false
            }
        }
    }

    /// True while something else than the game or the menus is shown.
    pub(super) fn in_interlude(&self) -> bool {
        self.loading.is_some() || self.cinema.is_some()
    }

    /// The player doesn't want to see what is shown.
    pub(super) fn skip_interlude(&mut self) {
        if let Some(loading) = &mut self.loading {
            loading.times.skipped = true;
        }
        self.skip_movie();
    }

    /// One frame of what is shown instead of the game.
    pub(super) fn interlude_frame(&mut self, elapsed: Duration, event_loop: &ActiveEventLoop) {
        self.play_on_meanwhile(elapsed);
        let clicked = self.input.take_click();
        if self.input.take_right_click() || clicked {
            self.skip_interlude();
            self.wait_release = true; // this click doesn't walk
        }
        let Some(mut loading) = self.loading.take() else {
            self.movie_frame();
            return;
        };
        loading.times.advance(elapsed.as_secs_f32());
        if loading.times.is_over() {
            self.appearing = Some(Instant::now());
            self.reload_palette();
            self.render();
            return;
        }
        self.draw_loading(&loading);
        // The picture is on the screen: now the work may take its time. It
        // may put a whole new game in this one's place.
        if loading.times.is_up()
            && let Some(job) = loading.job.take()
        {
            loading.times.done = true;
            if !self.do_job(job, event_loop) {
                self.reload_palette();
                return;
            }
        }
        self.loading = Some(loading);
    }

    fn draw_loading(&mut self, loading: &Loading) {
        let Some(g) = &mut self.graphics else { return };
        let Some(image) = loading.image.frame(0, 0) else {
            return;
        };
        // The picture goes into the atlas's place kept for it: with all of
        // Hellfire's graphics loaded there may be no other room that big.
        let batch = &mut self.overlay_batch;
        batch.clear();
        match g.sprites.screen_image(&g.gpu, image) {
            Ok(picture) => batch.sprite(picture, [0.0, 0.0], Shade::PLAIN),
            Err(e) => log::warn!("{e}"),
        }
        let palette = loading.palette.brightened(self.settings.gamma);
        g.sprites.set_palette(&g.gpu, &palette);
        let bar = loading.picture.bar();
        let [red, green, blue] = palette.colors[usize::from(bar.color)];
        let width = (bar.width as f32 * loading.times.progress()).round();
        batch.rect(
            [bar.left as f32, bar.top as f32],
            [width, bar.height as f32],
            [red, green, blue, 255],
        );
        let dark = ((1.0 - loading.times.light()) * 255.0) as u8;
        batch.rect([0.0, 0.0], VIEW, [0, 0, 0, dark]);
        g.draw_boxed(batch, View::IDENTITY, &self.settings);
    }

    /// How dark the game still is after a loading screen, 0 to 255.
    pub(super) fn darkness(&self) -> u8 {
        let appearing = self.appearing.map_or(0, |since| {
            let gone = since.elapsed().as_secs_f32() / GAME_FADE.as_secs_f32();
            ((1.0 - gone.min(1.0)) * 255.0) as u8
        });
        let resting = self.resting.map_or(0, |(since, _)| {
            (super::rest_shade(since.elapsed().as_secs_f32()) * 255.0) as u8
        });
        appearing.max(resting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `times` in frames of a 60th of a second until `until`, and
    /// returns how many seconds that took.
    fn run(times: &mut Times, until: impl Fn(&Times) -> bool) -> f32 {
        let mut seconds = 0.0;
        while !until(times) {
            times.advance(1.0 / 60.0);
            seconds += 1.0 / 60.0;
            assert!(seconds < 10.0, "never: {times:?}");
        }
        seconds
    }

    #[test]
    fn a_loading_screen_takes_about_a_second() {
        let mut times = Times::default();
        assert_eq!((times.light(), times.progress()), (0.0, 0.0));
        let mut seconds = run(&mut times, Times::is_up);
        assert_eq!(times.light(), 1.0);
        times.done = true;
        seconds += run(&mut times, |t| t.progress() == 1.0);
        seconds += run(&mut times, Times::is_over);
        assert_eq!(times.light(), 0.0);
        assert!((1.0..1.2).contains(&seconds), "{seconds}");
    }

    #[test]
    fn it_waits_for_the_work() {
        let mut times = Times::default();
        for _ in 0..600 {
            times.advance(1.0 / 60.0);
        }
        assert!(!times.is_over());
        assert_eq!(times.light(), 1.0);
        // A long frame (the work) isn't a long step.
        times = Times {
            clock: FADE,
            done: true,
            skipped: false,
        };
        times.advance(3.0);
        assert!(times.clock < 0.3);
    }

    #[test]
    fn skipping_ends_it_once_the_work_is_done() {
        let mut times = Times {
            skipped: true,
            ..Times::default()
        };
        run(&mut times, Times::is_up);
        assert!(times.clock < FULL, "not before the work is done");
        times.done = true;
        let seconds = run(&mut times, Times::is_over);
        assert!(seconds < 0.3, "{seconds}");
    }
}
