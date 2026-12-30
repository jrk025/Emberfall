//! The part of [`App`] that plays the original's movies (see
//! `docs/mechanics/cutscenes.md`). While one plays, the game and menus are
//! paused (see [`App::in_interlude`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use d1_assets::Assets;
use d1_core::character::Class;
use d1_core::dungeon::Theme;
use d1_core::sound::Music;
use d1_formats::{Movie, Wav};
use d1_render::{Shade, View};
use d1_ui::Menu;

use super::App;

const LOGO: &str = "logo";
const INTRO: &str = "diablo1";
const HELLFIRE_INTRO: &str = "Hellfire";
const LAZARUS: &str = "fprst3";
/// The last scene of the ending, shown again and again.
const LAST_SCENE: &str = "loopdend";
/// The music of the last scene, which has no sound of its own.
const LAST_MUSIC: Theme = Theme::Catacombs;
/// The line Lazarus says after his movie.
const LAZARUS_LINE: &str = "vile13";

/// The movies are shown this many times as big, on the 640×480 view.
const SCALE: f32 = 2.0;
/// A movie that interrupts the game can't be skipped this early: the player
/// may still be fighting.
const DEAF: Duration = Duration::from_secs(1);

/// The movies after the victory of a hero of this class.
fn ending(class: Class) -> [&'static str; 3] {
    let first = match class {
        Class::Sorcerer | Class::Monk => "diabvic1",
        Class::Warrior => "diabvic2",
        Class::Rogue => "diabvic3",
    };
    [first, "diabend", LAST_SCENE]
}

/// What happens after the last movie.
enum Then {
    /// What was there before goes on.
    GoOn,
    /// Someone says this line.
    Say(&'static str),
    /// The game is over.
    MainMenu,
    /// Diablo is dead: the host is asked whether all go on, the others wait.
    Together,
}

/// The movies being played.
pub(super) struct Cinema {
    /// The movies to come after this one.
    rest: VecDeque<&'static str>,
    then: Then,
    show: Show,
    began: Instant,
    /// The player has seen enough of this one.
    skipped: bool,
}

/// One movie and when which of its frames is due.
struct Show {
    movie: Movie,
    /// It begins again after its end.
    again: bool,
    /// How often it has begun again.
    round: usize,
}

impl Show {
    /// Opens the movie `name`, and unpacks its sound.
    fn open(name: &str, assets: &mut Assets) -> Result<(Show, Option<Wav>), String> {
        let bytes = assets.read(&format!("gendata\\{name}.smk"));
        let movie = Movie::parse(bytes.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let sound = movie.sound().map_err(|e| e.to_string())?;
        let show = Show {
            movie,
            again: name == LAST_SCENE,
            round: 0,
        };
        Ok((show, sound))
    }

    /// Unpacks the frame that is due `time` after the beginning. False if the
    /// movie is over by then.
    fn go_to(&mut self, time: Duration) -> Result<bool, String> {
        let frames = self.movie.frame_count();
        let due = (time.as_nanos() / self.movie.frame_time().as_nanos()) as usize;
        if frames == 0 || (due >= frames && !self.again) {
            return Ok(false);
        }
        if due / frames != self.round {
            self.round = due / frames;
            self.movie.rewind();
        }
        // Frames are changes to the one before, so none can be left out.
        while self.movie.position() <= due % frames {
            self.movie.next_frame().map_err(|e| e.to_string())?;
        }
        Ok(true)
    }
}

impl App {
    /// What is shown when the program starts: the logo, and the first time
    /// the intro.
    pub(super) fn play_opening(&mut self) {
        let mut movies = vec![LOGO];
        if !self.play.intro_seen {
            movies.push(self.intro());
        }
        self.play_movies(movies, Then::GoOn);
        if self.cinema.is_some() {
            self.play.intro_seen = true;
        }
    }

    pub(super) fn play_intro(&mut self) {
        self.play_movies([self.intro()], Then::GoOn);
    }

    fn intro(&self) -> &'static str {
        if self.hellfire() {
            HELLFIRE_INTRO
        } else {
            INTRO
        }
    }

    /// Diablo is dead: the ending, then the main menu. With others, unless
    /// that was the hardest game, everybody stays until the host goes on.
    pub(super) fn play_ending(&mut self) {
        self.close_panels();
        let harder = self.world.quests.difficulty.next();
        let then = match self.party {
            Some(_) if harder.is_some() => Then::Together,
            _ => Then::MainMenu,
        };
        self.play_movies(ending(self.class()), then);
    }

    /// A monster says `line`; a movie may come before it.
    pub(super) fn monster_says(&mut self, line: &'static str) {
        if line == LAZARUS_LINE {
            self.play_movies([LAZARUS], Then::Say(line));
        } else {
            self.show_speech(line);
        }
    }

    fn play_movies(&mut self, movies: impl IntoIterator<Item = &'static str>, then: Then) {
        if let Some(audio) = &mut self.audio {
            audio.stop_music();
            audio.stop_voice();
        }
        let wanted = self.options.movies && self.benchmark.is_none() && self.graphics.is_some();
        let movies = movies.into_iter().filter(|_| wanted).collect();
        self.next_movie(movies, then);
    }

    /// Plays the first of `movies` that can be played. Without one, `then`
    /// happens.
    fn next_movie(&mut self, mut movies: VecDeque<&'static str>, then: Then) {
        while let Some(name) = movies.pop_front() {
            let (show, sound) = match Show::open(name, &mut self.assets) {
                Ok(opened) => opened,
                Err(e) => {
                    log::warn!("can't play the movie {name}: {e}");
                    continue;
                }
            };
            if self.sound_log {
                log::info!("movie {name}");
            }
            if name == LAST_SCENE {
                self.play_music(Music::Theme(LAST_MUSIC));
            }
            if let (Some(audio), Some(sound)) = (&mut self.audio, sound) {
                audio.play_voice(&sound, false);
            }
            self.cinema = Some(Cinema {
                rest: movies,
                then,
                show,
                began: Instant::now(),
                skipped: false,
            });
            return;
        }
        self.appearing = Some(0.0);
        self.reload_palette();
        match then {
            Then::GoOn => self.start_music(),
            Then::Say(line) => {
                self.start_music();
                self.show_speech(line);
            }
            Then::Together => self.after_the_ending(),
            Then::MainMenu => {
                let mut menu = self.menus(Menu::new);
                if let Some((file, next)) = self.go_on.take() {
                    menu.offer_next(file, next);
                }
                self.leave_game(menu);
            }
        }
    }

    /// The host has gone on: no more of the ending.
    pub(super) fn cut_movies(&mut self) {
        if let Some(cinema) = &mut self.cinema {
            cinema.rest.clear();
            cinema.skipped = true;
        }
    }

    /// The player doesn't want to see more of this movie.
    pub(super) fn skip_movie(&mut self) {
        let in_game = self.menu.is_none();
        if let Some(cinema) = &mut self.cinema
            && !(in_game && cinema.began.elapsed() < DEAF)
        {
            cinema.skipped = true;
        }
    }

    /// One frame of the movie that is playing.
    pub(super) fn movie_frame(&mut self) {
        let Some(mut cinema) = self.cinema.take() else {
            return;
        };
        let shown = cinema.show.go_to(cinema.began.elapsed());
        if let Err(e) = &shown {
            log::warn!("a movie breaks off: {e}");
        }
        if cinema.skipped || shown != Ok(true) {
            if let Some(audio) = &mut self.audio {
                audio.stop_voice();
            }
            self.next_movie(cinema.rest, cinema.then);
            return;
        }
        self.draw_movie(&cinema.show.movie);
        self.cinema = Some(cinema);
    }

    fn draw_movie(&mut self, movie: &Movie) {
        let Some(g) = &mut self.graphics else { return };
        // The frame goes into the atlas's place kept for it.
        let batch = &mut self.overlay_batch;
        batch.clear();
        match g.sprites.screen_image(&g.gpu, movie.picture()) {
            Ok(picture) => {
                let (w, h) = picture.size();
                let middle = |view: f32, size: u32| ((view / SCALE - size as f32) / 2.0).floor();
                let corner = [middle(640.0, w), middle(480.0, h)];
                batch.sprite(picture, corner, Shade::PLAIN);
            }
            Err(e) => log::warn!("{e}"),
        }
        let palette = movie.palette().brightened(self.settings.gamma);
        g.sprites.set_palette(&g.gpu, &palette);
        let view = View {
            scale: SCALE,
            ..View::IDENTITY
        };
        g.draw_boxed(batch, view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A movie of 5 frames without anything in them, 100 ms each.
    fn show(again: bool) -> Show {
        let frames = 5;
        let mut file = vec![0; 104];
        file[..4].copy_from_slice(b"SMK2");
        for (at, value) in [(4, 4u32), (8, 4), (12, frames), (16, 100), (52, 4)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        for _ in 0..frames {
            file.extend(4u32.to_le_bytes());
        }
        // What each holds; no trees; what is in each.
        file.resize(file.len() + 5 + 4 + 5 * 4, 0);
        Show {
            movie: Movie::parse(file).unwrap(),
            again,
            round: 0,
        }
    }

    #[test]
    fn frames_come_when_they_are_due() {
        let mut show = show(false);
        let mut at = |ms| {
            let on = show.go_to(Duration::from_millis(ms)).unwrap();
            (on, show.movie.position())
        };
        assert_eq!(at(0), (true, 1));
        assert_eq!(at(99), (true, 1));
        assert_eq!(at(100), (true, 2));
        assert_eq!(at(430), (true, 5), "two frames at once after a pause");
        assert_eq!(at(499), (true, 5));
        assert!(!at(500).0, "the end");
    }

    #[test]
    fn the_last_scene_begins_again() {
        let mut show = show(true);
        let mut at = |ms| {
            assert!(show.go_to(Duration::from_millis(ms)).unwrap());
            show.movie.position()
        };
        assert_eq!([at(450), at(500), at(720)], [5, 1, 3]);
        assert_eq!(at(100_000), 1);
    }

    #[test]
    fn every_class_has_its_ending() {
        let firsts = Class::ALL.map(|class| ending(class)[0]);
        assert_eq!(firsts, ["diabvic2", "diabvic3", "diabvic1", "diabvic1"]);
    }
}
