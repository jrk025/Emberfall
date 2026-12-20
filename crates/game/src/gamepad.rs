//! Gamepads: which buttons are down and where the sticks are. What they do
//! in the game is decided in `app/pad.rs`.
//!
//! [`Gamepad`] reads all connected pads (through the `gilrs` crate) into one
//! [`Pad`]. `Pad` has no hardware code, so tests and [`Script`]s can use it.

use std::collections::HashSet;
use std::time::Duration;

use gilrs::{Axis, Button, EventType, Gilrs};

/// A button, by its name on an Xbox pad. On others the one in the same
/// place counts: PlayStation's cross is `A`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadButton {
    /// The lower one of the four on the right.
    A,
    /// The right one.
    B,
    /// The left one.
    X,
    /// The upper one.
    Y,
    /// Above the left trigger.
    LeftShoulder,
    /// Above the right trigger.
    RightShoulder,
    /// Under the left index finger.
    LeftTrigger,
    /// Under the right index finger.
    RightTrigger,
    /// "View" or "Share", left of the middle.
    Select,
    /// "Menu" or "Options", right of the middle.
    Start,
    /// The left stick pressed in.
    LeftStick,
    /// The right stick pressed in.
    RightStick,
    /// The D-pad's upper arrow.
    Up,
    /// The D-pad's lower arrow.
    Down,
    /// The D-pad's left arrow.
    Left,
    /// The D-pad's right arrow.
    Right,
}

use PadButton::*;

/// The arrows of the D-pad.
const ARROWS: [PadButton; 4] = [Up, Down, Left, Right];
/// Every button with its name in a [`Script`] and what `gilrs` calls it.
const BUTTONS: [(PadButton, &str, Button); 16] = [
    (A, "a", Button::South),
    (B, "b", Button::East),
    (X, "x", Button::West),
    (Y, "y", Button::North),
    (LeftShoulder, "lb", Button::LeftTrigger),
    (RightShoulder, "rb", Button::RightTrigger),
    (LeftTrigger, "lt", Button::LeftTrigger2),
    (RightTrigger, "rt", Button::RightTrigger2),
    (Select, "select", Button::Select),
    (Start, "start", Button::Start),
    (LeftStick, "l3", Button::LeftThumb),
    (RightStick, "r3", Button::RightThumb),
    (Up, "up", Button::DPadUp),
    (Down, "down", Button::DPadDown),
    (Left, "left", Button::DPadLeft),
    (Right, "right", Button::DPadRight),
];

/// Sticks never rest exactly in the middle: pushed less than this far
/// (1 is all the way) they count as let go.
const DEAD_ZONE: f32 = 0.35;
/// For a stick to act like an arrow it must be pushed this far.
const ARROW_ZONE: f32 = 0.6;
/// A held arrow acts again after this time, and then at this pace.
const FIRST_REPEAT: Duration = Duration::from_millis(400);
const NEXT_REPEAT: Duration = Duration::from_millis(90);

/// An arrow that acts now: just pressed, or held long enough to repeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    /// Which one ([`PadButton::Up`] and so on).
    pub button: PadButton,
    /// It was held down.
    pub repeat: bool,
    /// The left stick did it rather than the D-pad.
    pub by_stick: bool,
}

/// The buttons and sticks of the gamepad.
#[derive(Debug, Default)]
pub struct Pad {
    held: HashSet<PadButton>,
    /// Presses (`true`) and releases since the last [`Pad::take_events`].
    events: Vec<(PadButton, bool)>,
    /// Both sticks, each as how far to the right and up.
    left: (f32, f32),
    right: (f32, f32),
    /// The arrow being held, and how long until it acts again.
    arrow: Option<(PadButton, Duration)>,
}

impl Pad {
    /// `button` went down or up.
    pub fn button(&mut self, button: PadButton, down: bool) {
        let changed = if down {
            self.held.insert(button)
        } else {
            self.held.remove(&button)
        };
        if changed {
            self.events.push((button, down));
        }
    }

    /// The left stick is pushed `right` and `up`.
    pub fn push_left(&mut self, right: f32, up: f32) {
        self.left = (right, up);
    }

    /// Lets go of everything, for example when the window loses the focus.
    pub fn release_all(&mut self) {
        let held = self.held.drain();
        self.events.extend(held.map(|button| (button, false)));
        self.left = (0.0, 0.0);
        self.right = (0.0, 0.0);
    }

    /// True if the player is doing something with the pad.
    pub fn is_used(&self) -> bool {
        !self.held.is_empty() || !self.events.is_empty() || self.pointer_push() != (0.0, 0.0)
    }

    /// True while `button` is down.
    pub fn is_held(&self, button: PadButton) -> bool {
        self.held.contains(&button)
    }

    /// Returns and forgets the presses (`true`) and releases since the last
    /// call.
    pub fn take_events(&mut self) -> Vec<(PadButton, bool)> {
        std::mem::take(&mut self.events)
    }

    /// Where the left stick is pushed, as how far to the right and up.
    pub fn stick(&self) -> Option<(f32, f32)> {
        (length(self.left) > DEAD_ZONE).then_some(self.left)
    }

    /// Pointer speed to the right and up, each -1 to 1, from whichever stick
    /// is pushed further. The curve is steep, so small pushes allow fine
    /// aiming.
    pub fn pointer_push(&self) -> (f32, f32) {
        let stick = if length(self.left) > length(self.right) {
            self.left
        } else {
            self.right
        };
        let pushed = length(stick);
        if pushed <= DEAD_ZONE {
            return (0.0, 0.0);
        }
        let share = ((pushed - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0);
        let by = share * share / pushed;
        (stick.0 * by, stick.1 * by)
    }

    /// The arrow that acts now, `elapsed` after the last call. The left
    /// stick works like the D-pad.
    pub fn arrow(&mut self, elapsed: Duration) -> Option<Arrow> {
        let on_pad = ARROWS.into_iter().find(|b| self.is_held(*b));
        let Some(button) = on_pad.or(self.stick_arrow()) else {
            self.arrow = None;
            return None;
        };
        let repeat = match self.arrow {
            Some((before, wait)) if before == button => {
                if wait > elapsed {
                    self.arrow = Some((button, wait - elapsed));
                    return None;
                }
                true
            }
            _ => false,
        };
        let wait = if repeat { NEXT_REPEAT } else { FIRST_REPEAT };
        self.arrow = Some((button, wait));
        Some(Arrow {
            button,
            repeat,
            by_stick: on_pad.is_none(),
        })
    }

    /// The arrow the left stick stands for.
    fn stick_arrow(&self) -> Option<PadButton> {
        let (right, up) = self.left;
        if right.abs().max(up.abs()) < ARROW_ZONE {
            return None;
        }
        Some(match (right.abs() > up.abs(), right > 0.0, up > 0.0) {
            (true, true, _) => Right,
            (true, false, _) => Left,
            (false, _, true) => Up,
            (false, _, false) => Down,
        })
    }
}

fn length((x, y): (f32, f32)) -> f32 {
    x.hypot(y)
}

/// The connected gamepads, all of them feeding one [`Pad`].
#[derive(Default)]
pub struct Gamepad {
    /// Their buttons and sticks.
    pub pad: Pad,
    /// `None` until [`Gamepad::open`], or if the system has no support.
    source: Option<Gilrs>,
    script: Option<Script>,
}

impl Gamepad {
    /// No gamepad yet, only what `script` presses.
    pub fn new(script: Option<Script>) -> Gamepad {
        Gamepad {
            script,
            ..Gamepad::default()
        }
    }

    /// Starts listening to the real ones. Windows wants the game's window
    /// to be there first.
    pub fn open(&mut self) {
        match Gilrs::new() {
            Ok(source) => {
                for (_, gamepad) in source.gamepads() {
                    log::info!("Gamepad: {}", gamepad.name());
                }
                self.source = Some(source);
            }
            Err(e) => log::warn!("no gamepads: {e}"),
        }
    }

    /// Takes in what happened in the last `elapsed`. Without the `focus` the
    /// pads are meant for another program.
    pub fn update(&mut self, elapsed: Duration, focus: bool) {
        self.read_pads(focus);
        // After the real pads, so that one lying still can't undo the steps.
        if let Some(script) = &mut self.script {
            script.play(elapsed, &mut self.pad);
        }
    }

    /// Takes in what the real pads did.
    fn read_pads(&mut self, focus: bool) {
        let Some(source) = &mut self.source else {
            return;
        };
        while let Some(event) = source.next_event() {
            match event.event {
                EventType::Connected => {
                    log::info!("Gamepad: {}", source.gamepad(event.id).name());
                }
                EventType::Disconnected => self.pad.release_all(),
                _ if !focus => {}
                EventType::ButtonPressed(button, _) => press(&mut self.pad, button, true),
                EventType::ButtonReleased(button, _) => press(&mut self.pad, button, false),
                EventType::AxisChanged(axis, value, _) => match axis {
                    Axis::LeftStickX => self.pad.left.0 = value,
                    Axis::LeftStickY => self.pad.left.1 = value,
                    Axis::RightStickX => self.pad.right.0 = value,
                    Axis::RightStickY => self.pad.right.1 = value,
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

/// Hands a button of `gilrs` to `pad`.
fn press(pad: &mut Pad, button: Button, down: bool) {
    if let Some((button, ..)) = BUTTONS.iter().find(|(.., theirs)| *theirs == button) {
        pad.button(*button, down);
    }
}

/// Things to do with a gamepad, one after the other (`--pad`), for trying
/// the game out without one.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// The steps still to come, the next one last.
    steps: Vec<Step>,
    /// The step under way and how much longer it takes.
    now: Option<(Step, Duration)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Step {
    buttons: Vec<PadButton>,
    stick: (f32, f32),
    time: Duration,
}

/// How long a step takes unless it says so.
const STEP_TICKS: u32 = 2;
/// The length of a tick, which steps are measured in.
const TICK: Duration = Duration::from_millis(50);

impl Script {
    /// Reads steps separated by spaces: buttons (`a`, `lb+x`), a push of
    /// the left stick to the right and up (`-1,0.5`) or `wait`, each with
    /// the number of ticks it takes if not 2 (`1,0:20`).
    pub fn parse(text: &str) -> Result<Script, String> {
        let step = |word: &str| {
            let wrong =
                || format!("--pad: '{word}' is not a step (e.g. a, lb+x, 1,0:20 or wait:10)");
            let (what, ticks) = match word.split_once(':') {
                Some((what, ticks)) => (what, ticks.parse().map_err(|_| wrong())?),
                None => (word, STEP_TICKS),
            };
            let mut step = Step {
                buttons: Vec::new(),
                stick: (0.0, 0.0),
                time: TICK * ticks,
            };
            if let Some((right, up)) = what.split_once(',') {
                let number = |text: &str| text.parse::<f32>().map_err(|_| wrong());
                step.stick = (number(right)?, number(up)?);
            } else if what != "wait" {
                for name in what.split('+') {
                    let button = BUTTONS.iter().find(|(_, known, _)| *known == name);
                    step.buttons.push(button.ok_or_else(wrong)?.0);
                }
            }
            Ok(step)
        };
        let steps: Result<Vec<Step>, String> = text.split_whitespace().rev().map(step).collect();
        Ok(Script {
            steps: steps?,
            now: None,
        })
    }

    /// Goes on for `elapsed`, pressing and letting go on `pad`.
    fn play(&mut self, elapsed: Duration, pad: &mut Pad) {
        // A long frame (a level being loaded) doesn't skip steps.
        let elapsed = elapsed.min(TICK);
        if let Some((step, left)) = &mut self.now {
            if *left > elapsed {
                *left -= elapsed;
                // Held all along, whatever a real pad said meanwhile.
                if step.stick != (0.0, 0.0) {
                    pad.push_left(step.stick.0, step.stick.1);
                }
                return;
            }
            for &button in &step.buttons {
                pad.button(button, false);
            }
            pad.push_left(0.0, 0.0);
            self.now = None;
        }
        if let Some(step) = self.steps.pop() {
            for &button in &step.buttons {
                pad.button(button, true);
            }
            pad.push_left(step.stick.0, step.stick.1);
            let time = step.time;
            self.now = Some((step, time));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(20);

    #[test]
    fn every_button_has_its_own_name_and_place() {
        for (i, (button, name, theirs)) in BUTTONS.iter().enumerate() {
            for (other, other_name, other_theirs) in &BUTTONS[i + 1..] {
                assert!(button != other && name != other_name && theirs != other_theirs);
            }
        }
        let mut pad = Pad::default();
        press(&mut pad, Button::South, true);
        press(&mut pad, Button::Mode, true); // not used
        assert_eq!(pad.take_events(), vec![(A, true)]);
    }

    #[test]
    fn presses_are_told_once_and_all_are_let_go() {
        let mut pad = Pad::default();
        assert!(!pad.is_used());
        pad.button(A, true);
        pad.button(A, true);
        assert!(pad.is_held(A) && pad.is_used());
        assert_eq!(pad.take_events(), vec![(A, true)]);
        assert!(pad.is_used(), "still held");
        pad.push_left(1.0, 0.0);
        pad.release_all();
        assert_eq!(pad.take_events(), vec![(A, false)]);
        assert!(!pad.is_used());
    }

    #[test]
    fn a_stick_that_is_let_go_or_worn_does_nothing() {
        let mut pad = Pad::default();
        pad.push_left(0.2, -0.2);
        assert_eq!(pad.stick(), None);
        assert_eq!(pad.pointer_push(), (0.0, 0.0));
        assert!(!pad.is_used());
        pad.push_left(0.0, 1.0);
        assert_eq!(pad.stick(), Some((0.0, 1.0)));
        assert_eq!(pad.pointer_push(), (0.0, 1.0));
        // The right one moves the pointer too, slowly when pushed a little.
        pad.push_left(0.0, 0.0);
        pad.right = (-0.6, 0.0);
        let (right, up) = pad.pointer_push();
        assert!((-0.2..-0.1).contains(&right) && up == 0.0, "{right}");
        assert_eq!(pad.stick(), None);
    }

    #[test]
    fn held_arrows_repeat_after_a_while() {
        let mut pad = Pad::default();
        pad.button(Down, true);
        let first = pad.arrow(FRAME).unwrap();
        assert_eq!((first.button, first.repeat), (Down, false));
        let frames = (0..100).filter(|_| pad.arrow(FRAME).is_some()).count();
        // 2 seconds: after 0.4, then about every 0.1.
        assert!((14..=18).contains(&frames), "{frames}");
        pad.button(Down, false);
        assert_eq!(pad.arrow(FRAME), None);

        pad.push_left(-0.8, 0.5);
        let arrow = pad.arrow(FRAME).unwrap();
        assert_eq!(
            (arrow.button, arrow.repeat, arrow.by_stick),
            (Left, false, true)
        );
        pad.push_left(0.1, 0.8);
        assert_eq!(pad.arrow(FRAME).unwrap().button, Up);
        pad.push_left(0.4, 0.4);
        assert_eq!(pad.arrow(FRAME), None);
    }

    #[test]
    fn scripts_press_and_let_go() {
        let mut script = Script::parse("lb+x 1,-0.5:1 wait a:1").unwrap();
        let mut pad = Pad::default();
        script.play(FRAME, &mut pad);
        assert_eq!(pad.take_events(), vec![(LeftShoulder, true), (X, true)]);
        script.play(TICK, &mut pad);
        assert!(pad.is_held(X));
        script.play(TICK, &mut pad);
        assert!(!pad.is_held(X));
        assert_eq!(pad.stick(), Some((1.0, -0.5)));
        script.play(TICK, &mut pad);
        assert_eq!(pad.stick(), None);
        pad.take_events();
        for _ in 0..5 {
            script.play(TICK, &mut pad);
        }
        assert_eq!(pad.take_events(), vec![(A, true), (A, false)]);

        for wrong in ["z", "1,x", "a:b", "a+"] {
            let error = Script::parse(wrong).unwrap_err();
            assert!(error.contains(wrong), "{error}");
        }
    }
}
