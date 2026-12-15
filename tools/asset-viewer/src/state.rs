//! What the viewer is showing, and how the keys change it. No window or GPU
//! code here, so this part can be tested on its own.

use std::fs::File;
use std::io::BufReader;

use d1_formats::{IndexedImage, Palette, Pcx, SpriteKind, SpriteSheet, Translation};
use d1_mpq::Archive;

/// The palette selected at start-up for sprites.
const DEFAULT_PALETTE: &str = "levels\\towndata\\town.pal";

/// A file that has been read and parsed.
enum Loaded {
    Sprite(SpriteSheet),
    /// Boxed because a PCX (with its palette) is much bigger than the other variants.
    Pcx(Box<Pcx>),
    Error(String),
}

/// Everything the viewer shows: which file, frame, palette and so on.
pub struct ViewerState {
    archive: Archive<BufReader<File>>,
    /// Viewable files (sprites and PCX images), sorted.
    images: Vec<String>,
    /// Palette files, sorted.
    palettes: Vec<String>,
    /// Color translation (TRN) files, sorted.
    translations: Vec<String>,

    image_index: usize,
    loaded: Loaded,
    group: usize,
    frame: usize,
    /// Width chosen by hand with `[` / `]`; `None` = inferred.
    width_override: Option<u32>,

    palette_index: usize,
    palette: Palette,
    /// For PCX files: use the palette stored in the file.
    use_file_palette: bool,
    translation_index: Option<usize>,
    translation: Option<Translation>,

    /// Is the animation playing?
    pub playing: bool,
    /// Animation speed in frames per second.
    pub fps: u32,
    /// Integer zoom factor (pixel-perfect scaling).
    pub zoom: u32,
}

impl ViewerState {
    /// Builds the file lists from the listfile's names and opens the first
    /// image (or `start`, if given and found).
    pub fn new(
        archive: Archive<BufReader<File>>,
        names: &[String],
        start: Option<&str>,
    ) -> ViewerState {
        let with_ext = |exts: &[&str]| -> Vec<String> {
            let mut list: Vec<String> = names
                .iter()
                .filter(|n| {
                    let lower = n.to_ascii_lowercase();
                    exts.iter().any(|e| lower.ends_with(e)) && archive.contains(n)
                })
                .cloned()
                .collect();
            list.sort_by_key(|n| n.to_ascii_lowercase());
            list
        };
        let images: Vec<String> = with_ext(&[".cel", ".cl2", ".pcx"])
            .into_iter()
            // Level tiles use a different encoding (Phase 5).
            .filter(|n| !(n.to_ascii_lowercase().starts_with("levels\\") && n.ends_with(".cel")))
            .collect();
        let palettes = with_ext(&[".pal"]);
        let translations = with_ext(&[".trn"]);

        let palette_index = palettes
            .iter()
            .position(|p| p.eq_ignore_ascii_case(DEFAULT_PALETTE))
            .unwrap_or(0);
        let image_index = start
            .and_then(|s| images.iter().position(|n| n.eq_ignore_ascii_case(s)))
            .unwrap_or(0);

        let mut state = ViewerState {
            archive,
            images,
            palettes,
            translations,
            image_index,
            loaded: Loaded::Error("nothing loaded".into()),
            group: 0,
            frame: 0,
            width_override: None,
            palette_index,
            palette: Palette::grayscale(),
            use_file_palette: true,
            translation_index: None,
            translation: None,
            playing: true,
            fps: 10,
            zoom: 2,
        };
        state.load_palette();
        state.load_image();
        state
    }

    /// Number of viewable images.
    pub fn image_count(&self) -> usize {
        self.images.len()
    }

    fn load_image(&mut self) {
        self.group = 0;
        self.frame = 0;
        self.width_override = None;
        let Some(name) = self.images.get(self.image_index).cloned() else {
            self.loaded = Loaded::Error("no images in the listfile".into());
            return;
        };
        self.loaded = match self.archive.read_file(&name) {
            Err(e) => Loaded::Error(e.to_string()),
            Ok(data) if name.to_ascii_lowercase().ends_with(".pcx") => match Pcx::parse(&data) {
                Ok(pcx) => Loaded::Pcx(Box::new(pcx)),
                Err(e) => Loaded::Error(e.to_string()),
            },
            Ok(data) => match SpriteSheet::parse(&data, SpriteKind::from_file_name(&name)) {
                Ok(sheet) => Loaded::Sprite(sheet),
                Err(e) => Loaded::Error(e.to_string()),
            },
        };
    }

    fn load_palette(&mut self) {
        if let Some(name) = self.palettes.get(self.palette_index) {
            match self.archive.read_file(name).map(|d| Palette::parse(&d)) {
                Ok(Ok(palette)) => self.palette = palette,
                _ => self.palette = Palette::grayscale(),
            }
        }
    }

    fn load_translation(&mut self) {
        self.translation = self
            .translation_index
            .and_then(|i| self.translations.get(i))
            .and_then(|name| self.archive.read_file(name).ok())
            .and_then(|data| Translation::parse(&data).ok());
    }

    /// Moves `delta` files forward (negative = back), wrapping around.
    pub fn step_image(&mut self, delta: i64) {
        self.image_index = wrap(self.image_index, delta, self.images.len());
        self.load_image();
    }

    /// Jumps to the first (`to_end = false`) or last image.
    pub fn jump_image(&mut self, to_end: bool) {
        self.image_index = if to_end {
            self.images.len().saturating_sub(1)
        } else {
            0
        };
        self.load_image();
    }

    /// Moves `delta` frames forward within the current group, wrapping around.
    pub fn step_frame(&mut self, delta: i64) {
        if let Loaded::Sprite(sheet) = &self.loaded {
            self.frame = wrap(self.frame, delta, sheet.frame_count(self.group));
        }
    }

    /// Switches to the next group (direction), keeping the frame if possible.
    pub fn step_group(&mut self, delta: i64) {
        if let Loaded::Sprite(sheet) = &self.loaded {
            self.group = wrap(self.group, delta, sheet.group_count());
            self.frame = self
                .frame
                .min(sheet.frame_count(self.group).saturating_sub(1));
        }
    }

    /// Selects the next/previous palette file.
    pub fn step_palette(&mut self, delta: i64) {
        self.use_file_palette = false;
        self.palette_index = wrap(self.palette_index, delta, self.palettes.len());
        self.load_palette();
    }

    /// For PCX files: switch between the file's own palette and the selected one.
    pub fn toggle_file_palette(&mut self) {
        self.use_file_palette = !self.use_file_palette;
    }

    /// Cycles through "no translation", then every TRN file.
    pub fn step_translation(&mut self, delta: i64) {
        // Position 0 = none, 1.. = translations[0..].
        let position = self.translation_index.map_or(0, |i| i + 1);
        let next = wrap(position, delta, self.translations.len() + 1);
        self.translation_index = next.checked_sub(1);
        self.load_translation();
    }

    /// Adjusts the width by hand (for files where inference is wrong).
    pub fn adjust_width(&mut self, delta: i64) {
        let current = self.current_width().unwrap_or(1) as i64;
        self.width_override = Some((current + delta).max(1) as u32);
    }

    /// Goes back to the inferred width.
    pub fn reset_width(&mut self) {
        self.width_override = None;
    }

    /// The width used for the current frame.
    fn current_width(&self) -> Option<u32> {
        match &self.loaded {
            Loaded::Sprite(sheet) => self.width_override.or_else(|| {
                sheet
                    .infer_frame_width(self.group, self.frame)
                    .or_else(|| sheet.infer_group_width(self.group))
            }),
            Loaded::Pcx(pcx) => Some(pcx.image.width),
            Loaded::Error(_) => None,
        }
    }

    /// Advances the animation by one frame (called by the timer).
    pub fn advance_animation(&mut self) {
        if self.playing {
            self.step_frame(1);
        }
    }

    /// Does the current file have more than one frame to animate?
    pub fn is_animated(&self) -> bool {
        matches!(&self.loaded, Loaded::Sprite(s) if s.frame_count(self.group) > 1)
    }

    /// The image to draw right now (with the translation applied), or an error.
    pub fn current_image(&self) -> Result<IndexedImage, String> {
        let image = match &self.loaded {
            Loaded::Error(e) => return Err(e.clone()),
            Loaded::Pcx(pcx) => pcx.image.clone(),
            Loaded::Sprite(sheet) => {
                let width = self.current_width().ok_or("width unknown — use [ and ]")?;
                sheet
                    .decode_frame(self.group, self.frame, width)
                    .map_err(|e| e.to_string())?
            }
        };
        Ok(match &self.translation {
            Some(trn) => trn.apply(&image),
            None => image,
        })
    }

    /// The palette to draw with right now.
    pub fn current_palette(&self) -> &Palette {
        self.file_palette().unwrap_or(&self.palette)
    }

    /// The palette stored in the current PCX file, if it has one and it's in use.
    fn file_palette(&self) -> Option<&Palette> {
        match &self.loaded {
            Loaded::Pcx(pcx) if self.use_file_palette => pcx.palette.as_ref(),
            _ => None,
        }
    }

    /// One-line description for the window title.
    pub fn title(&self) -> String {
        let name = self
            .images
            .get(self.image_index)
            .map_or("-", String::as_str);
        let mut parts = vec![format!(
            "[{}/{}] {name}",
            self.image_index + 1,
            self.images.len()
        )];
        match &self.loaded {
            Loaded::Sprite(sheet) => {
                parts.push(format!(
                    "group {}/{} frame {}/{}",
                    self.group + 1,
                    sheet.group_count(),
                    self.frame + 1,
                    sheet.frame_count(self.group)
                ));
                let width = self.current_width().map_or("?".into(), |w| w.to_string());
                let how = if self.width_override.is_some() {
                    " (manual)"
                } else {
                    ""
                };
                parts.push(format!("width {width}{how}"));
            }
            Loaded::Pcx(pcx) => parts.push(format!("{}x{}", pcx.image.width, pcx.image.height)),
            Loaded::Error(e) => parts.push(format!("ERROR: {e}")),
        }
        let palette_name = match self.file_palette() {
            Some(_) => "(file's own)",
            None => self
                .palettes
                .get(self.palette_index)
                .map_or("-", String::as_str),
        };
        parts.push(format!("palette {palette_name}"));
        if let Some(trn) = self
            .translation_index
            .and_then(|i| self.translations.get(i))
        {
            parts.push(format!("trn {trn}"));
        }
        parts.push(format!(
            "{}x zoom, {} fps{}",
            self.zoom,
            self.fps,
            if self.playing { "" } else { ", paused" }
        ));
        parts.join(" | ")
    }
}

/// `(index + delta) mod len`, for moving through lists with wrap-around.
fn wrap(index: usize, delta: i64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (index as i64 + delta).rem_euclid(len as i64) as usize
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wrap_goes_around_both_ways() {
        assert_eq!(wrap(0, -1, 5), 4);
        assert_eq!(wrap(4, 1, 5), 0);
        assert_eq!(wrap(2, 13, 5), 0);
        assert_eq!(wrap(0, 1, 0), 0);
    }
}
