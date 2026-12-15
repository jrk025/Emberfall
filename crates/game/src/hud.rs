//! The big messages over the game: the pause and the ending screen.

use d1_render::SpriteBatch;
use d1_ui::control_panel::PANEL_SIZE;
use d1_ui::{Fonts, TextColor};

/// Shows in the middle of the view that the game is paused.
pub fn build_pause(batch: &mut SpriteBatch, fonts: &Fonts, (w, h): (f32, f32)) {
    let top = ((h - PANEL_SIZE.1 - fonts.big.line_height()) / 2.0).round();
    let at = [w / 2.0, top];
    fonts.big.draw_centered(batch, "PAUSE", at, TextColor::Gold);
}
