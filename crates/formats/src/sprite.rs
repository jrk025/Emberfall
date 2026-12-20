//! CEL and CL2 sprite files (see `docs/mechanics/sprites.md`).
//!
//! A [`SpriteSheet`] splits a file into groups and frames without decoding
//! pixels. Frames are decoded on demand with [`SpriteSheet::decode_frame`],
//! because the width has to be known (or inferred) first.

use crate::error::{FormatError, Result, u16_at, u32_at};
use crate::image::IndexedImage;

/// Which of the two sprite encodings a file uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteKind {
    /// `.cel`: runs end at row ends; frame header optional.
    Cel,
    /// `.cl2`: runs may cross rows, fill runs exist; frame header always present.
    Cl2,
}

impl SpriteKind {
    /// Guesses the kind from a file name's extension (`.cl2` → CL2, else CEL).
    pub fn from_file_name(name: &str) -> SpriteKind {
        if name.to_ascii_lowercase().ends_with(".cl2") {
            SpriteKind::Cl2
        } else {
            SpriteKind::Cel
        }
    }
}

/// Size of the optional frame header in bytes.
const FRAME_HEADER_SIZE: u16 = 10;

/// A sprite file split into groups (for example 8 directions) of frames.
#[derive(Debug, Clone)]
pub struct SpriteSheet {
    kind: SpriteKind,
    /// `groups[g][f]` = the raw bytes of frame `f` of group `g`.
    groups: Vec<Vec<Vec<u8>>>,
}

impl SpriteSheet {
    /// Splits a CEL or CL2 file into its groups and frames.
    pub fn parse(bytes: &[u8], kind: SpriteKind) -> Result<SpriteSheet> {
        let first = u32_at(bytes, 0, "sprite header")? as usize;

        // A plain frame list ends with an offset equal to the file size.
        let end_offset = first
            .checked_mul(4)
            .and_then(|n| n.checked_add(4))
            .and_then(|at| u32_at(bytes, at, "sprite header").ok());
        let groups = if end_offset == Some(bytes.len() as u32) {
            vec![parse_frame_list(bytes)?]
        } else {
            // Otherwise `first` is the offset of the first group, right after
            // the table of group offsets.
            if first == 0 || !first.is_multiple_of(4) || first > bytes.len() {
                return Err(FormatError::Invalid(
                    "neither a frame list nor a group table".into(),
                ));
            }
            let group_count = first / 4;
            let mut groups = Vec::with_capacity(group_count);
            for g in 0..group_count {
                // Offsets inside a group are relative to the group's start,
                // and its frames can lie anywhere after it, so pass the rest
                // of the file.
                let start = u32_at(bytes, g * 4, "group table")? as usize;
                let group = bytes
                    .get(start..)
                    .ok_or_else(|| FormatError::Invalid(format!("group {g} is out of range")))?;
                groups.push(parse_frame_list(group)?);
            }
            groups
        };
        Ok(SpriteSheet { kind, groups })
    }

    /// The encoding of this file.
    pub fn kind(&self) -> SpriteKind {
        self.kind
    }

    /// Number of groups (1 for most files, 8 for directional animations).
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// Number of frames in a group.
    pub fn frame_count(&self, group: usize) -> usize {
        self.groups.get(group).map_or(0, Vec::len)
    }

    fn frame(&self, group: usize, frame: usize) -> Result<&[u8]> {
        self.groups
            .get(group)
            .and_then(|g| g.get(frame))
            .map(Vec::as_slice)
            .ok_or_else(|| FormatError::Invalid(format!("no frame {frame} in group {group}")))
    }

    /// Tries to work out the width of one frame from its data alone.
    /// Returns `None` if the frame doesn't contain enough information.
    pub fn infer_frame_width(&self, group: usize, frame: usize) -> Option<u32> {
        let data = self.frame(group, frame).ok()?;
        let (header, body) = split_frame_header(self.kind, data).ok()?;

        // Best source: the offset of row 32 in the frame header.
        if let Some(row32) = header.and_then(|h| h.row_offsets[0].checked_sub(h.size))
            && row32 > 0
        {
            let (pixels, _) = decode_runs(self.kind, body.get(..row32 as usize)?).ok()?;
            if !pixels.is_empty() && pixels.len().is_multiple_of(32) {
                return Some(pixels.len() as u32 / 32);
            }
        }

        // CEL fallback: rows always end on a run boundary.
        if self.kind == SpriteKind::Cel {
            let (pixels, run_ends) = decode_runs(self.kind, body).ok()?;
            let total = pixels.len();
            // is_run_end[p] = does a run end exactly at pixel position p?
            let mut is_run_end = vec![false; total + 1];
            for end in run_ends {
                is_run_end[end] = true;
            }
            return (2..=total)
                .find(|&w| total % w == 0 && (w..=total).step_by(w).all(|p| is_run_end[p]))
                .map(|w| w as u32);
        }
        None
    }

    /// Infers the width shared by the frames of a group: the first frame
    /// whose width can be inferred decides.
    pub fn infer_group_width(&self, group: usize) -> Option<u32> {
        (0..self.frame_count(group)).find_map(|f| self.infer_frame_width(group, f))
    }

    /// Decodes one frame with the given width.
    pub fn decode_frame(&self, group: usize, frame: usize, width: u32) -> Result<IndexedImage> {
        if width == 0 {
            return Err(FormatError::Invalid("width 0".into()));
        }
        let data = self.frame(group, frame)?;
        let (_, body) = split_frame_header(self.kind, data)?;
        let (pixels, _) = decode_runs(self.kind, body)?;
        let width_px = width as usize;
        if pixels.len() % width_px != 0 {
            return Err(FormatError::Invalid(format!(
                "{} pixels don't make whole rows of width {width}",
                pixels.len()
            )));
        }
        // The data is bottom row first: reverse the order of the rows.
        let rows: Vec<&[Option<u8>]> = pixels.chunks(width_px).rev().collect();
        Ok(IndexedImage {
            width,
            height: rows.len() as u32,
            pixels: rows.concat(),
        })
    }
}

/// Splits one frame list (`count, offsets..., end, data`) into frame byte slices.
fn parse_frame_list(bytes: &[u8]) -> Result<Vec<Vec<u8>>> {
    let count = u32_at(bytes, 0, "frame count")? as usize;
    if count > 10_000 {
        return Err(FormatError::Invalid(format!(
            "{count} frames is not plausible"
        )));
    }
    let offsets = (0..=count)
        .map(|i| u32_at(bytes, 4 + i * 4, "frame offsets").map(|o| o as usize))
        .collect::<Result<Vec<usize>>>()?;
    offsets
        .windows(2)
        .enumerate()
        .map(|(i, pair)| {
            bytes
                .get(pair[0]..pair[1])
                .map(<[u8]>::to_vec)
                .ok_or_else(|| FormatError::Invalid(format!("frame {i} is out of range")))
        })
        .collect()
}

/// The optional 10-byte header at the start of a frame.
#[derive(Debug, Clone, Copy)]
struct FrameHeader {
    /// Header size (10).
    size: u16,
    /// Offsets (from the frame start) of rows 32, 64, 96, 128; 0 = not present.
    row_offsets: [u16; 4],
}

/// Separates a frame's header (if it has one) from its pixel data.
fn split_frame_header(kind: SpriteKind, data: &[u8]) -> Result<(Option<FrameHeader>, &[u8])> {
    let first = u16_at(data, 0, "frame").ok();
    let has_header = match kind {
        SpriteKind::Cl2 => true,
        SpriteKind::Cel => first == Some(FRAME_HEADER_SIZE),
    };
    if !has_header {
        return Ok((None, data));
    }
    let size = u16_at(data, 0, "frame header")?;
    if size < FRAME_HEADER_SIZE {
        return Err(FormatError::Invalid(format!("frame header size {size}")));
    }
    let mut row_offsets = [0u16; 4];
    for (i, offset) in row_offsets.iter_mut().enumerate() {
        *offset = u16_at(data, 2 + i * 2, "frame header")?;
    }
    let body = data.get(size as usize..).ok_or(FormatError::TooShort {
        what: "frame header",
    })?;
    Ok((Some(FrameHeader { size, row_offsets }), body))
}

/// Decodes the run-length data of a frame into one long line of pixels
/// (bottom row first). Also returns the pixel position where each run ends,
/// which CEL width inference needs.
fn decode_runs(kind: SpriteKind, mut data: &[u8]) -> Result<(Vec<Option<u8>>, Vec<usize>)> {
    let mut pixels = Vec::new();
    let mut run_ends = Vec::new();
    let too_short = FormatError::TooShort { what: "pixel run" };

    while let Some((&control, rest)) = data.split_first() {
        data = rest;
        match (kind, control) {
            // CEL: 0x01–0x7F literal pixels.
            (SpriteKind::Cel, 0x01..=0x7F) | (SpriteKind::Cl2, 0xBF..=0xFF) => {
                let count = match kind {
                    SpriteKind::Cel => control as usize,
                    SpriteKind::Cl2 => 256 - control as usize,
                };
                let (literal, rest) = data.split_at_checked(count).ok_or(too_short.clone())?;
                pixels.extend(literal.iter().map(|&i| Some(i)));
                data = rest;
            }
            // CEL: 0x80–0xFF transparent run.
            (SpriteKind::Cel, 0x80..=0xFF) => {
                pixels.resize(pixels.len() + 256 - control as usize, None);
            }
            // CL2: 0x80–0xBE fill run of one color.
            (SpriteKind::Cl2, 0x80..=0xBE) => {
                let (&color, rest) = data.split_first().ok_or(too_short.clone())?;
                pixels.resize(pixels.len() + (0xBF - control) as usize, Some(color));
                data = rest;
            }
            // CL2: 0x00–0x7F transparent run.
            (SpriteKind::Cl2, _) => pixels.resize(pixels.len() + control as usize, None),
            // CEL 0x00 isn't a valid control byte.
            (SpriteKind::Cel, _) => {
                return Err(FormatError::Invalid("CEL control byte 0".into()));
            }
        }
        run_ends.push(pixels.len());
    }
    Ok((pixels, run_ends))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a single-list sprite file from frame byte strings.
    fn frame_list(frames: &[Vec<u8>]) -> Vec<u8> {
        let header_len = 4 + 4 * (frames.len() + 1);
        let mut out = (frames.len() as u32).to_le_bytes().to_vec();
        let mut offset = header_len;
        for frame in frames {
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += frame.len();
        }
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        for frame in frames {
            out.extend_from_slice(frame);
        }
        out
    }

    #[test]
    fn decodes_a_cel_frame_bottom_up() {
        // 3x2 image. Bottom row: 1 transparent + 2 literal; top row: 3 literal.
        let frame = vec![0xFF, 0x02, 7, 8, 0x03, 1, 2, 3];
        let file = frame_list(&[frame]);
        let sheet = SpriteSheet::parse(&file, SpriteKind::Cel).unwrap();
        assert_eq!(sheet.group_count(), 1);
        assert_eq!(sheet.frame_count(0), 1);
        assert_eq!(sheet.infer_frame_width(0, 0), Some(3));
        let image = sheet.decode_frame(0, 0, 3).unwrap();
        assert_eq!(image.height, 2);
        assert_eq!(
            image.pixels,
            vec![Some(1), Some(2), Some(3), None, Some(7), Some(8)]
        );
    }

    #[test]
    fn decodes_cl2_fill_and_cross_row_runs() {
        // 10-byte header (no row-32 offset), then: fill 3×color 5 (0xBC),
        // literal 1 pixel (0xFF) = 9, transparent 2 (spills into row 2),
        // literal 2 pixels (0xFE).
        let mut frame = vec![10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        frame.extend_from_slice(&[0xBC, 5, 0xFF, 9, 0x02, 0xFE, 1, 2]);
        let file = frame_list(&[frame]);
        let sheet = SpriteSheet::parse(&file, SpriteKind::Cl2).unwrap();
        let image = sheet.decode_frame(0, 0, 4).unwrap();
        assert_eq!(image.height, 2);
        // Bottom row (decoded first) is [5,5,5,9]; top row is [_,_,1,2].
        assert_eq!(
            image.pixels,
            vec![
                None,
                None,
                Some(1),
                Some(2),
                Some(5),
                Some(5),
                Some(5),
                Some(9)
            ]
        );
    }

    #[test]
    fn infers_width_from_the_row_32_offset() {
        // 32 rows of width 4: each row is one 4-pixel literal run (0xFC).
        let mut body = Vec::new();
        for row in 0..33u8 {
            body.extend_from_slice(&[0xFC, row, row, row, row]);
        }
        let row32_offset = 10 + 32 * 5;
        let mut frame = vec![10, 0];
        frame.extend_from_slice(&(row32_offset as u16).to_le_bytes());
        frame.extend_from_slice(&[0; 6]);
        frame.extend_from_slice(&body);
        let sheet = SpriteSheet::parse(&frame_list(&[frame]), SpriteKind::Cl2).unwrap();
        assert_eq!(sheet.infer_frame_width(0, 0), Some(4));
        assert_eq!(sheet.decode_frame(0, 0, 4).unwrap().height, 33);
    }

    #[test]
    fn parses_groups() {
        let one = frame_list(&[vec![0x01, 1]]);
        let two = frame_list(&[vec![0x01, 2], vec![0x01, 3]]);
        let mut file = Vec::new();
        file.extend_from_slice(&8u32.to_le_bytes());
        file.extend_from_slice(&(8 + one.len() as u32).to_le_bytes());
        file.extend_from_slice(&one);
        file.extend_from_slice(&two);
        let sheet = SpriteSheet::parse(&file, SpriteKind::Cel).unwrap();
        assert_eq!(sheet.group_count(), 2);
        assert_eq!(sheet.frame_count(0), 1);
        assert_eq!(sheet.frame_count(1), 2);
        assert_eq!(sheet.decode_frame(1, 1, 1).unwrap().pixels, vec![Some(3)]);
    }

    #[test]
    fn rejects_garbage_and_wrong_widths() {
        assert!(SpriteSheet::parse(&[1, 2, 3], SpriteKind::Cel).is_err());
        let file = frame_list(&[vec![0x03, 1, 2, 3]]);
        let sheet = SpriteSheet::parse(&file, SpriteKind::Cel).unwrap();
        assert!(sheet.decode_frame(0, 0, 2).is_err());
        assert!(sheet.decode_frame(0, 0, 0).is_err());
        assert!(sheet.decode_frame(0, 5, 3).is_err());
    }
}
