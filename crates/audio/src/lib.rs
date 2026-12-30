//! # d1-audio
//!
//! Plays Diablo's sounds with the [kira] audio library (see D7 and D32 in
//! ENGINE.md). There are three tracks, each with its own volume:
//!
//! * **Effects**: loudness and side come from the game logic
//!   (`d1_core::sound::loudness`). The same sound is not restarted within
//!   80 ms, and a "once" sound not while it is still playing.
//! * **Music** loops and cross-fades when the track changes.
//! * **Voices** play one at a time.
//!
//! Effects and voices can get a room echo ([`Echo`]); music never does.
//! Decoded WAV files are kept by name, so each is decoded only once.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use d1_formats::Wav;
use kira::effect::delay::{DelayBuilder, DelayHandle};
use kira::effect::filter::FilterBuilder;
use kira::effect::reverb::{ReverbBuilder, ReverbHandle};
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Mix, Panning, Tween,
};

/// How long music takes to fade out and in when the area changes.
pub const MUSIC_FADE: Duration = Duration::from_secs(1);

/// The same effect isn't started again sooner than this.
pub const RESTART_GAP: Duration = Duration::from_millis(80);

/// Volume steps: 0 (off) to this (full).
pub const MAX_VOLUME: u8 = 10;

/// The three kinds of sound, each with its own volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The area's music.
    Music,
    /// Everything that happens in the world.
    Effects,
    /// Speech.
    Voices,
}

/// How a place sounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Echo {
    /// How long it goes on: from 0 to almost 1.
    pub size: f32,
    /// How fast the high tones are gone: 0 for bare stone, 1 for soft earth.
    pub softness: f32,
    /// How much of it is heard, from 0 to 1.
    pub strength: f32,
    /// How loud a sound comes back from the walls, from 0 to 1.
    pub answer: f32,
}

/// Voices get less echo than effects, so they stay easy to understand.
const VOICE_ECHO: f32 = 0.6;

/// How long a sound takes to come back from the walls.
const ANSWER_AFTER: Duration = Duration::from_millis(170);
/// How loud it comes back once more, compared to the time before.
const ANSWER_AGAIN: Decibels = Decibels(-7.0);
/// Walls keep the tones above this for themselves (Hz).
const ANSWER_TONES: f64 = 2800.0;

/// The room around a track: the walls answer first, so that short sounds
/// are heard to echo too, then the sound dies away.
struct Room {
    answer: DelayHandle,
    rest: ReverbHandle,
}

/// The effects of a [`Room`], silent at first.
fn room_effects() -> (DelayBuilder, ReverbBuilder) {
    let answer = DelayBuilder::new()
        .delay_time(ANSWER_AFTER)
        .feedback(ANSWER_AGAIN)
        .with_feedback_effect(FilterBuilder::new().cutoff(ANSWER_TONES))
        .mix(Mix(0.0));
    (answer, ReverbBuilder::new().mix(Mix(0.0)))
}

impl Room {
    fn around(track: &mut TrackBuilder) -> Room {
        let (answer, rest) = room_effects();
        Room {
            answer: track.add_effect(answer),
            rest: track.add_effect(rest),
        }
    }

    /// Sounds like `echo` from now on, but only `part` of it is heard.
    fn set(&mut self, echo: Option<Echo>, part: f32) {
        if let Some(echo) = echo {
            let (size, softness) = (f64::from(echo.size), f64::from(echo.softness));
            self.rest.set_feedback(size, Tween::default());
            self.rest.set_damping(softness, Tween::default());
        }
        let (rest, answer) = echo.map_or((0.0, 0.0), |e| (e.strength, e.answer));
        self.rest.set_mix(Mix(rest * part), Tween::default());
        self.answer.set_mix(Mix(answer * part), Tween::default());
    }
}

/// The game's sound output.
pub struct Audio {
    /// Kept only so the sound device stays open.
    _manager: AudioManager<DefaultBackend>,
    music_track: TrackHandle,
    effects_track: TrackHandle,
    voice_track: TrackHandle,
    effects_room: Room,
    voice_room: Room,
    /// What the two are set to.
    echo: Option<Echo>,
    /// The voice playing (or last played).
    voice: Option<StaticSoundHandle>,
    /// The music playing: its file and handle.
    music: Option<(String, StaticSoundHandle)>,
    /// Decoded sounds by file name.
    cache: HashMap<String, StaticSoundData>,
    /// Effects started lately (for the restart rules).
    recent: Recent,
    /// Volume of music, effects and voices, 0–[`MAX_VOLUME`].
    volumes: [u8; 3],
}

impl Audio {
    /// Opens the default sound device. `None` if there is none (the game
    /// then runs silent).
    pub fn new() -> Option<Audio> {
        let mut manager = match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
        {
            Ok(manager) => manager,
            Err(e) => {
                log::warn!("no sound: {e}");
                return None;
            }
        };
        let builder = || TrackBuilder::new().sound_capacity(256);
        let mut with_echo = [builder(), builder()];
        let [effects_room, voice_room] = with_echo.each_mut().map(Room::around);
        let [effects, voices] = with_echo;
        let mut track = |builder| manager.add_sub_track(builder);
        let tracks = (track(builder()), track(effects), track(voices));
        let (music_track, effects_track, voice_track) = match tracks {
            (Ok(m), Ok(e), Ok(v)) => (m, e, v),
            _ => {
                log::warn!("no sound: can't make the mixer tracks");
                return None;
            }
        };
        Some(Audio {
            _manager: manager,
            music_track,
            effects_track,
            voice_track,
            effects_room,
            voice_room,
            echo: None,
            voice: None,
            music: None,
            cache: HashMap::new(),
            recent: Recent::default(),
            volumes: [MAX_VOLUME; 3],
        })
    }

    /// From now on everything sounds like in `echo`, or like outside.
    pub fn set_echo(&mut self, echo: Option<Echo>) {
        if echo == self.echo {
            return;
        }
        self.echo = echo;
        self.effects_room.set(echo, 1.0);
        if echo.is_none() {
            self.voice_room.set(None, 0.0);
        }
    }

    /// True if `name` has been loaded with [`Audio::load`].
    pub fn has(&self, name: &str) -> bool {
        self.cache.contains_key(name)
    }

    /// Keeps the decoded sound `name` for playing.
    pub fn load(&mut self, name: &str, wav: &Wav) {
        self.cache.insert(name.to_string(), sound_data(wav));
    }

    /// Plays effect `name` (loaded before) `decibels` louder (0 or less)
    /// and at `pan` (−1 left … 1 right). `once`: not while it's still
    /// playing. Returns false if the rules held it back.
    pub fn play_effect(&mut self, name: &str, decibels: f32, pan: f32, once: bool) -> bool {
        let Some(data) = self.cache.get(name) else {
            return false;
        };
        let now = Instant::now();
        if !self.recent.may_start(name, once, now) {
            return false;
        }
        let data = data
            .volume(Decibels(decibels))
            .panning(Panning(pan.clamp(-1.0, 1.0)));
        let length = data.duration();
        match self.effects_track.play(data) {
            Ok(_) => {
                self.recent.started(name, now, length);
                true
            }
            Err(e) => {
                log::warn!("can't play {name}: {e}");
                false
            }
        }
    }

    /// Loops music `name` (loaded before), fading out what played before.
    /// Nothing changes if it's already playing.
    pub fn play_music(&mut self, name: &str) {
        if self.music_name() == Some(name) {
            return;
        }
        self.stop_music();
        let Some(data) = self.cache.get(name) else {
            return;
        };
        let data = data.loop_region(..).fade_in_tween(fade());
        match self.music_track.play(data) {
            Ok(handle) => self.music = Some((name.to_string(), handle)),
            Err(e) => log::warn!("can't play {name}: {e}"),
        }
    }

    /// Fades the music out.
    pub fn stop_music(&mut self) {
        if let Some((_, mut handle)) = self.music.take() {
            handle.stop(fade());
        }
    }

    /// The music playing.
    pub fn music_name(&self) -> Option<&str> {
        self.music.as_ref().map(|(name, _)| name.as_str())
    }

    /// Plays a voice and stops the one before it. `here`: the speaker is in
    /// the room, so the voice gets the echo (a narrator does not).
    pub fn play_voice(&mut self, wav: &Wav, here: bool) {
        self.stop_voice();
        self.voice_room.set(self.echo.filter(|_| here), VOICE_ECHO);
        match self.voice_track.play(sound_data(wav)) {
            Ok(handle) => self.voice = Some(handle),
            Err(e) => log::warn!("can't play a voice: {e}"),
        }
    }

    /// Stops the voice that is playing, if any.
    pub fn stop_voice(&mut self) {
        if let Some(mut voice) = self.voice.take() {
            voice.stop(Tween::default());
        }
    }

    /// True while a voice is playing.
    pub fn voice_playing(&self) -> bool {
        self.voice
            .as_ref()
            .is_some_and(|v| v.state() != PlaybackState::Stopped)
    }

    /// The volume of `channel`, 0–[`MAX_VOLUME`].
    pub fn volume(&self, channel: Channel) -> u8 {
        self.volumes[channel as usize]
    }

    /// Sets the volume of `channel` (0 is off, [`MAX_VOLUME`] full).
    pub fn set_volume(&mut self, channel: Channel, volume: u8) {
        let volume = volume.min(MAX_VOLUME);
        self.volumes[channel as usize] = volume;
        let track = match channel {
            Channel::Music => &mut self.music_track,
            Channel::Effects => &mut self.effects_track,
            Channel::Voices => &mut self.voice_track,
        };
        track.set_volume(volume_decibels(volume), Tween::default());
    }
}

/// The fade used for music.
fn fade() -> Tween {
    Tween {
        duration: MUSIC_FADE,
        ..Tween::default()
    }
}

/// A volume step as decibels: steps are even on the decibel scale, from
/// −30 dB (step 1) to 0 dB (full); 0 is silence.
pub fn volume_decibels(volume: u8) -> Decibels {
    match volume.min(MAX_VOLUME) {
        0 => Decibels::SILENCE,
        v => Decibels(-30.0 * f32::from(MAX_VOLUME - v) / f32::from(MAX_VOLUME - 1)),
    }
}

/// One effect start, remembered for the restart rules.
#[derive(Debug, Clone)]
struct Start {
    name: String,
    at: Instant,
    ends: Instant,
}

/// The effects started lately.
#[derive(Debug, Clone, Default)]
struct Recent(Vec<Start>);

impl Recent {
    /// May effect `name` start at `now`?
    fn may_start(&mut self, name: &str, once: bool, now: Instant) -> bool {
        // Forget what is over and past the restart gap.
        self.0
            .retain(|s| now < s.ends || now.duration_since(s.at) < RESTART_GAP);
        !self.0.iter().any(|s| {
            s.name == name && (now.duration_since(s.at) < RESTART_GAP || (once && now < s.ends))
        })
    }

    /// Effect `name` started at `now` and lasts `length`.
    fn started(&mut self, name: &str, now: Instant, length: Duration) {
        self.0.push(Start {
            name: name.to_string(),
            at: now,
            ends: now + length,
        });
    }
}

/// A decoded WAV as kira sound data (mono plays on both sides).
fn sound_data(wav: &Wav) -> StaticSoundData {
    let frames: Arc<[Frame]> = if wav.channels == 2 {
        wav.samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[left, right]| Frame::new(left, right))
            .collect()
    } else {
        wav.samples.iter().map(|&s| Frame::from_mono(s)).collect()
    };
    StaticSoundData {
        sample_rate: wav.sample_rate,
        frames,
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_and_stereo_become_frames() {
        let mono = Wav {
            sample_rate: 22050,
            channels: 1,
            samples: vec![0.5, -0.5],
        };
        let data = sound_data(&mono);
        assert_eq!(data.frames.len(), 2);
        assert_eq!(data.frames[1], Frame::new(-0.5, -0.5));
        let stereo = Wav {
            sample_rate: 11025,
            channels: 2,
            samples: vec![0.25, -0.25],
        };
        let data = sound_data(&stereo);
        assert_eq!(&data.frames[..], &[Frame::new(0.25, -0.25)]);
        assert_eq!(data.sample_rate, 11025);
    }

    #[test]
    fn effects_overlap_but_not_too_soon() {
        let mut recent = Recent::default();
        let t = Instant::now();
        let long = Duration::from_secs(2);
        assert!(recent.may_start("chest", false, t));
        recent.started("chest", t, long);
        assert!(!recent.may_start("chest", false, t + Duration::from_millis(50)));
        assert!(recent.may_start("chest", false, t + Duration::from_millis(100)));
        assert!(recent.may_start("door", false, t + Duration::from_millis(10)));
    }

    #[test]
    fn once_sounds_wait_until_over() {
        let mut recent = Recent::default();
        let t = Instant::now();
        recent.started("zombied1", t, Duration::from_secs(1));
        assert!(!recent.may_start("zombied1", true, t + Duration::from_millis(500)));
        assert!(recent.may_start("zombied2", true, t + Duration::from_millis(500)));
        assert!(recent.may_start("zombied1", true, t + Duration::from_millis(1100)));
        assert!(recent.0.is_empty(), "forgot the finished sound");
    }

    /// `sound` (at 44100 Hz) as it is heard in `echo`.
    fn in_room(echo: Echo, sound: &mut [Frame]) {
        use kira::effect::EffectBuilder;
        use kira::info::MockInfoBuilder;
        let (answer, rest) = room_effects();
        let rest = rest
            .feedback(f64::from(echo.size))
            .damping(f64::from(echo.softness))
            .mix(Mix(echo.strength));
        let (answer, _handle) = answer.mix(Mix(echo.answer)).build();
        let (rest, _handle) = rest.build();
        let info = MockInfoBuilder::new().build();
        for mut effect in [answer, rest] {
            effect.init(44_100, 128);
            for part in sound.chunks_mut(128) {
                effect.on_start_processing();
                effect.process(part, 1.0 / 44_100.0, &info);
            }
        }
    }

    /// How loud a short click still is after `seconds` in `echo`, compared to
    /// the click.
    fn echo_after(echo: Echo, seconds: f32) -> f32 {
        let mut sound = vec![Frame::ZERO; 88_200];
        sound[..441].fill(Frame::from_mono(1.0));
        in_room(echo, &mut sound);
        let loudness = |from: usize| {
            let part = &sound[from..from + 4410];
            (part.iter().map(|f| f.left * f.left).sum::<f32>() / 441.0).sqrt()
        };
        loudness((seconds * 44_100.0) as usize) / loudness(0)
    }

    #[test]
    fn a_short_sound_echoes_and_dies_away() {
        let church = Echo {
            size: 0.86,
            softness: 0.25,
            strength: 0.35,
            answer: 0.25,
        };
        let (soon, late) = (echo_after(church, 0.15), echo_after(church, 1.2));
        assert!(soon > 0.08 && soon < 0.4, "{soon}");
        assert!(late < soon / 5.0, "{late}");
        let outside = Echo {
            strength: 0.0,
            answer: 0.0,
            ..church
        };
        assert_eq!(echo_after(outside, 0.15), 0.0);
    }

    #[test]
    fn volume_steps() {
        assert_eq!(volume_decibels(MAX_VOLUME), Decibels(0.0));
        assert_eq!(volume_decibels(1), Decibels(-30.0));
        assert_eq!(volume_decibels(0), Decibels::SILENCE);
        assert!(volume_decibels(5).0 < volume_decibels(6).0);
    }
}
