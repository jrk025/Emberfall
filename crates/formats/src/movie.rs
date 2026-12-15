//! Movies in the Smacker format (`.smk`): pictures of 256 colors with sound.
//! The format is described in `docs/mechanics/cutscenes.md`.
//!
//! [`Movie`] keeps the packed file and unpacks frames in order, because most
//! frames only store what changed since the one before. The sound is
//! unpacked all at once, so it can be played like any other sound.

use std::ops::Range;
use std::time::Duration;

use crate::error::{FormatError, Result, u32_at};
use crate::{IndexedImage, Palette, Wav};

/// What is reported when a movie ends too early.
const MOVIE: &str = "movie";

/// Where things are in the header.
const WIDTH: usize = 4;
const HEIGHT: usize = 8;
const FRAMES: usize = 12;
const FRAME_TIME: usize = 16;
const FLAGS: usize = 20;
const TREES_SIZE: usize = 52;
const SOUND_RATES: usize = 72;
const FRAME_SIZES: usize = 104;

/// Flags in the highest byte of a track's sound rate.
const SOUND_PACKED: u32 = 0x80 << 24;
const SOUND_THERE: u32 = 0x40 << 24;
const SOUND_16_BIT: u32 = 0x20 << 24;
const SOUND_STEREO: u32 = 0x10 << 24;

/// Frame flag: the frame has sound for the first track (Diablo's movies
/// only use that one).
const FIRST_TRACK: u8 = 1 << 1;
/// Frame flag: the frame has new colors.
const NEW_COLORS: u8 = 1;

/// The side of a block of pixels.
const BLOCK: usize = 4;

/// No real movie is bigger than this; a larger size means a broken file.
const LARGEST_SIDE: u32 = 4096;

/// A movie: what is in the file, and the frame unpacked last.
#[derive(Debug, Clone)]
pub struct Movie {
    bytes: Vec<u8>,
    /// Where each frame is in `bytes`, and what it holds.
    frames: Vec<(Range<usize>, u8)>,
    frame_time: Duration,
    sound: Option<SoundKind>,
    trees: PictureTrees,
    /// The number of the frame that comes next.
    next: usize,
    picture: IndexedImage,
    palette: Palette,
}

/// How a movie's sound is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SoundKind {
    sample_rate: u32,
    stereo: bool,
    sixteen_bit: bool,
}

/// The trees that pack the pictures.
#[derive(Debug, Clone)]
struct PictureTrees {
    patterns: WordTree,
    color_pairs: WordTree,
    pixels: WordTree,
    block_types: WordTree,
}

impl Movie {
    /// Reads a movie's header. No frame is unpacked yet.
    pub fn parse(bytes: Vec<u8>) -> Result<Movie> {
        let number = |at| u32_at(&bytes, at, MOVIE);
        if !bytes.starts_with(b"SMK2") {
            return Err(FormatError::Invalid("not an SMK2 movie".into()));
        }
        let (width, height) = (number(WIDTH)?, number(HEIGHT)?);
        let sides_fit = |side: u32| (1..=LARGEST_SIDE).contains(&side) && side.is_multiple_of(4);
        if !sides_fit(width) || !sides_fit(height) || number(FLAGS)? != 0 {
            return Err(FormatError::Invalid(format!(
                "a movie of {width}x{height} with flags {}",
                number(FLAGS)?
            )));
        }
        let frame_time = match number(FRAME_TIME)?.cast_signed() {
            0 => Duration::from_millis(100),
            time if time > 0 => Duration::from_millis(u64::from(time.unsigned_abs())),
            time => Duration::from_micros(u64::from(time.unsigned_abs()) * 10),
        };
        let rate = number(SOUND_RATES)?;
        let sound = (rate & SOUND_THERE != 0).then_some(SoundKind {
            sample_rate: rate & 0xFF_FFFF,
            stereo: rate & SOUND_STEREO != 0,
            sixteen_bit: rate & SOUND_16_BIT != 0,
        });
        if sound.is_some() && rate & SOUND_PACKED == 0 {
            return Err(FormatError::Invalid("a movie with unpacked sound".into()));
        }

        // After the header: the frames' sizes, their kinds, the trees, the
        // frames themselves.
        let count = number(FRAMES)? as usize;
        let too_short = FormatError::TooShort { what: MOVIE };
        let trees_start = FRAME_SIZES + count.checked_mul(5).ok_or(too_short.clone())?;
        let kinds = bytes
            .get(FRAME_SIZES + count * 4..trees_start)
            .ok_or(too_short.clone())?;
        let trees_end = trees_start + number(TREES_SIZE)? as usize;
        let packed_trees = bytes.get(trees_start..trees_end).ok_or(too_short.clone())?;
        let mut bits = Bits::new(packed_trees);
        let trees = PictureTrees {
            patterns: WordTree::read(&mut bits)?,
            color_pairs: WordTree::read(&mut bits)?,
            pixels: WordTree::read(&mut bits)?,
            block_types: WordTree::read(&mut bits)?,
        };
        let mut frames = Vec::with_capacity(count);
        let mut start = trees_end;
        for (i, &kind) in kinds.iter().enumerate() {
            // The two lowest bits of the size are flags.
            let end = start + (number(FRAME_SIZES + 4 * i)? & !3) as usize;
            if end > bytes.len() {
                return Err(too_short);
            }
            frames.push((start..end, kind));
            start = end;
        }
        Ok(Movie {
            frames,
            frame_time,
            sound,
            trees,
            next: 0,
            picture: IndexedImage {
                width,
                height,
                pixels: vec![Some(0); (width * height) as usize],
            },
            palette: Palette {
                colors: [[0; 3]; 256],
            },
            bytes,
        })
    }

    /// How many frames it has.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// How long each frame is shown.
    pub fn frame_time(&self) -> Duration {
        self.frame_time
    }

    /// How many frames have been unpacked: the number of the next one.
    pub fn position(&self) -> usize {
        self.next
    }

    /// The frame unpacked last. All its pixels have a color.
    pub fn picture(&self) -> &IndexedImage {
        &self.picture
    }

    /// The colors of the frame unpacked last.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Starts over with the first frame.
    pub fn rewind(&mut self) {
        self.next = 0;
        self.picture.pixels.fill(Some(0));
    }

    /// Unpacks the next frame. Returns false if there is none: then the last
    /// one stays.
    pub fn next_frame(&mut self) -> Result<bool> {
        let Some((range, kind)) = self.frames.get(self.next).cloned() else {
            return Ok(false);
        };
        let parts = FrameParts::split(&self.bytes[range], kind)?;
        if let Some(colors) = parts.colors {
            self.palette = new_colors(&self.palette, colors)?;
        }
        self.trees.forget_latest();
        draw_frame(&mut self.trees, parts.picture, &mut self.picture)?;
        self.next += 1;
        Ok(true)
    }

    /// The whole soundtrack, or `None` for a silent movie.
    pub fn sound(&self) -> Result<Option<Wav>> {
        let Some(kind) = self.sound else {
            return Ok(None);
        };
        let mut samples = Vec::new();
        for (range, has) in &self.frames {
            let parts = FrameParts::split(&self.bytes[range.clone()], *has)?;
            if let Some(packed) = parts.sound {
                unpack_sound(packed, kind, &mut samples)?;
            }
        }
        Ok(Some(Wav {
            sample_rate: kind.sample_rate,
            channels: if kind.stereo { 2 } else { 1 },
            samples,
        }))
    }
}

/// The parts of one frame, all still packed.
struct FrameParts<'a> {
    colors: Option<&'a [u8]>,
    /// The first track's sound, without its size.
    sound: Option<&'a [u8]>,
    picture: &'a [u8],
}

impl<'a> FrameParts<'a> {
    fn split(mut rest: &'a [u8], kind: u8) -> Result<FrameParts<'a>> {
        let too_short = || FormatError::TooShort { what: MOVIE };
        let mut colors = None;
        if kind & NEW_COLORS != 0 {
            let size = usize::from(*rest.first().ok_or_else(too_short)?) * 4;
            let (part, after) = rest.split_at_checked(size).ok_or_else(too_short)?;
            colors = Some(part.get(1..).ok_or_else(too_short)?);
            rest = after;
        }
        let mut sound = None;
        for track in (0..7).map(|t| FIRST_TRACK << t).filter(|t| kind & t != 0) {
            let size = u32_at(rest, 0, MOVIE)? as usize;
            let (part, after) = rest.split_at_checked(size).ok_or_else(too_short)?;
            if track == FIRST_TRACK {
                sound = Some(part.get(4..).ok_or_else(too_short)?);
            }
            rest = after;
        }
        Ok(FrameParts {
            colors,
            sound,
            picture: rest,
        })
    }
}

/// The colors after a frame's change to the `old` ones.
fn new_colors(old: &Palette, changes: &[u8]) -> Result<Palette> {
    let mut new = old.clone();
    let mut bytes = changes.iter().map(|&b| usize::from(b));
    let mut next = || bytes.next().ok_or(FormatError::TooShort { what: MOVIE });
    let mut at = 0;
    while at < 256 {
        let first = next()?;
        if first & 0x80 != 0 {
            at += (first & 0x7F) + 1; // these stay
        } else if first & 0x40 != 0 {
            let from = next()?;
            let count = (first & 0x3F) + 1;
            if from + count > 256 || at + count > 256 {
                return Err(FormatError::Invalid("a movie's colors".into()));
            }
            new.colors[at..at + count].copy_from_slice(&old.colors[from..from + count]);
            at += count;
        } else {
            // 0 to 63 becomes 0 to 255.
            let full = |v: usize| ((v & 63) * 4 + (v & 63) / 16) as u8;
            new.colors[at] = [full(first), full(next()?), full(next()?)];
            at += 1;
        }
    }
    Ok(new)
}

/// What is done with a run of blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Each block gets two colors in a pattern.
    TwoColors,
    /// Each pixel is given.
    AllPixels,
    /// The blocks stay as they were.
    Nothing,
    /// The blocks are filled with this color.
    Fill(u8),
}

/// What a value of the block type tree means: a change, and for how many
/// blocks.
fn block_run(value: u16) -> (Change, usize) {
    let change = match value & 3 {
        0 => Change::TwoColors,
        1 => Change::AllPixels,
        2 => Change::Nothing,
        _ => Change::Fill((value >> 8) as u8),
    };
    let run = usize::from(value >> 2 & 63);
    let blocks = if run < 59 { run + 1 } else { 128 << (run - 59) };
    (change, blocks)
}

/// Changes `picture` the way a packed frame says.
fn draw_frame(trees: &mut PictureTrees, packed: &[u8], picture: &mut IndexedImage) -> Result<()> {
    let width = picture.width as usize;
    let columns = width / BLOCK;
    let blocks = columns * (picture.height as usize / BLOCK);
    let mut bits = Bits::new(packed);
    let mut block = 0;
    while block < blocks {
        let (change, run) = block_run(trees.block_types.next(&mut bits)?);
        let end = (block + run).min(blocks);
        while block < end {
            let corner = block / columns * BLOCK * width + block % columns * BLOCK;
            let mut rows = (0..BLOCK).map(|row| {
                let start = corner + row * width;
                start..start + BLOCK
            });
            match change {
                Change::Nothing => {}
                Change::Fill(color) => {
                    rows.for_each(|row| picture.pixels[row].fill(Some(color)));
                }
                Change::TwoColors => {
                    let [low, high] = trees.color_pairs.next(&mut bits)?.to_le_bytes();
                    let pattern = trees.patterns.next(&mut bits)?;
                    for (i, pixel) in rows.flatten().enumerate() {
                        let color = if pattern >> i & 1 == 1 { high } else { low };
                        picture.pixels[pixel] = Some(color);
                    }
                }
                Change::AllPixels => rows.try_for_each(|row| {
                    let right = trees.pixels.next(&mut bits)?.to_le_bytes();
                    let left = trees.pixels.next(&mut bits)?.to_le_bytes();
                    let colors = [left[0], left[1], right[0], right[1]];
                    picture.pixels[row].copy_from_slice(&colors.map(Some));
                    Ok(())
                })?,
            }
            block += 1;
        }
    }
    Ok(())
}

/// Unpacks one frame's sound and adds it to `samples`.
fn unpack_sound(packed: &[u8], kind: SoundKind, samples: &mut Vec<f32>) -> Result<()> {
    let size = u32_at(packed, 0, MOVIE)? as usize;
    let mut bits = Bits::new(&packed[4..]);
    if !bits.bit()? {
        return Ok(()); // silence
    }
    let (stereo, sixteen_bit) = (bits.bit()?, bits.bit()?);
    if (stereo, sixteen_bit) != (kind.stereo, kind.sixteen_bit) {
        return Err(FormatError::Invalid("a movie's sound changes".into()));
    }
    let channels = if stereo { 2 } else { 1 };
    let sample_bytes = if sixteen_bit { 2 } else { 1 };
    // Per channel one tree for the low bytes and one for the high bytes.
    let mut trees = Vec::new();
    for _ in 0..channels * sample_bytes {
        trees.push(ByteTree::read_whole(&mut bits)?);
    }
    // 8-bit samples are handled as the high byte of 16-bit ones.
    let mut latest = [0u16; 2];
    for channel in (0..channels).rev() {
        let high = bits.byte()?;
        let low = if sixteen_bit { bits.byte()? } else { 0 };
        latest[channel] = u16::from_le_bytes([low, high]);
    }
    for i in 0..size / sample_bytes {
        let channel = i % channels;
        let value = &mut latest[channel];
        // The first ones are there already.
        if i >= channels {
            let trees = &trees[channel * sample_bytes..][..sample_bytes];
            let mut change = [0; 2];
            for (byte, tree) in change[2 - sample_bytes..].iter_mut().zip(trees) {
                *byte = tree.next(&mut bits)?;
            }
            *value = value.wrapping_add(u16::from_le_bytes(change));
        }
        // 8-bit sound counts from 0, 16-bit sound is signed.
        let signed = if sixteen_bit {
            value.cast_signed()
        } else {
            (*value ^ 0x8000).cast_signed()
        };
        samples.push(f32::from(signed) / 32768.0);
    }
    Ok(())
}

/// Reads bits, the lowest of every byte first.
struct Bits<'a> {
    bytes: &'a [u8],
    /// The next bit's number, counted from the first byte's lowest.
    at: usize,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8]) -> Bits<'a> {
        Bits { bytes, at: 0 }
    }

    fn bit(&mut self) -> Result<bool> {
        let byte = self.bytes.get(self.at / 8);
        let byte = byte.ok_or(FormatError::TooShort { what: MOVIE })?;
        let bit = byte >> (self.at % 8) & 1 == 1;
        self.at += 1;
        Ok(bit)
    }

    fn byte(&mut self) -> Result<u8> {
        let mut value = 0;
        for i in 0..8 {
            value |= u8::from(self.bit()?) << i;
        }
        Ok(value)
    }

    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }
}

/// A Huffman tree. A branch's left child is the next node; the branch stores
/// the index of its right child.
#[derive(Debug, Clone)]
struct Tree<T> {
    nodes: Vec<Node<T>>,
}

#[derive(Debug, Clone, Copy)]
enum Node<T> {
    Leaf(T),
    Branch(usize),
}

impl<T: Copy> Tree<T> {
    /// Reads a tree whose leaves are read by `leaf`.
    fn read<'a>(
        bits: &mut Bits<'a>,
        mut leaf: impl FnMut(&mut Bits<'a>) -> Result<T>,
    ) -> Result<Tree<T>> {
        let mut nodes = Vec::new();
        // Branches whose right child hasn't been read yet.
        let mut open = Vec::new();
        loop {
            if bits.bit()? {
                open.push(nodes.len());
                nodes.push(Node::Branch(0)); // filled in below
                continue;
            }
            nodes.push(Node::Leaf(leaf(bits)?));
            match open.pop() {
                Some(branch) => nodes[branch] = Node::Branch(nodes.len()),
                None => return Ok(Tree { nodes }),
            }
        }
    }

    /// Reads a code and returns the value it stands for.
    fn next(&self, bits: &mut Bits) -> Result<T> {
        let mut at = 0;
        loop {
            match self.nodes[at] {
                Node::Leaf(value) => return Ok(value),
                Node::Branch(right) => at = if bits.bit()? { right } else { at + 1 },
            }
        }
    }
}

/// A tree of bytes; without one, every value is 0.
struct ByteTree(Option<Tree<u8>>);

impl ByteTree {
    /// Reads the tree with the bit before it, which says if there is one,
    /// and the unused bit after it.
    fn read_whole(bits: &mut Bits) -> Result<ByteTree> {
        if !bits.bit()? {
            return Ok(ByteTree(None));
        }
        let tree = Tree::read(bits, Bits::byte)?;
        bits.bit()?;
        Ok(ByteTree(Some(tree)))
    }

    fn next(&self, bits: &mut Bits) -> Result<u8> {
        self.0.as_ref().map_or(Ok(0), |tree| tree.next(bits))
    }
}

/// A leaf of a [`WordTree`].
#[derive(Debug, Clone, Copy)]
enum Word {
    Value(u16),
    /// The latest value (0) or one of the two before it.
    Again(usize),
}

/// A tree of 16-bit values that remembers the latest three.
#[derive(Debug, Clone)]
struct WordTree {
    tree: Option<Tree<Word>>,
    latest: [u16; 3],
}

impl WordTree {
    fn read(bits: &mut Bits) -> Result<WordTree> {
        let mut tree = None;
        if bits.bit()? {
            let (low, high) = (ByteTree::read_whole(bits)?, ByteTree::read_whole(bits)?);
            let markers = [bits.word()?, bits.word()?, bits.word()?];
            tree = Some(Tree::read(bits, |bits| {
                let value = u16::from_le_bytes([low.next(bits)?, high.next(bits)?]);
                let again = markers.iter().position(|&m| m == value);
                Ok(again.map_or(Word::Value(value), Word::Again))
            })?);
            bits.bit()?;
        }
        let latest = [0; 3];
        Ok(WordTree { tree, latest })
    }

    fn next(&mut self, bits: &mut Bits) -> Result<u16> {
        let Some(tree) = &self.tree else {
            return Ok(0);
        };
        let value = match tree.next(bits)? {
            Word::Value(value) => value,
            Word::Again(which) => self.latest[which],
        };
        if value != self.latest[0] {
            self.latest = [value, self.latest[0], self.latest[1]];
        }
        Ok(value)
    }
}

impl PictureTrees {
    /// Every frame starts without knowing the values before it.
    fn forget_latest(&mut self) {
        for tree in [
            &mut self.patterns,
            &mut self.color_pairs,
            &mut self.pixels,
            &mut self.block_types,
        ] {
            tree.latest = [0; 3];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes bits, the lowest of every byte first.
    #[derive(Default)]
    struct Writer {
        bits: Vec<bool>,
    }

    impl Writer {
        fn number(&mut self, value: u32, count: usize) {
            self.bits.extend((0..count).map(|i| value >> i & 1 == 1));
        }

        fn code(&mut self, code: &str) {
            self.bits.extend(code.chars().map(|c| c == '1'));
        }

        /// A byte tree with two leaves: the code of `zero` is 0, of `one` 1.
        fn two_bytes(&mut self, zero: u8, one: u8) {
            self.code("110");
            self.number(zero.into(), 8);
            self.code("0");
            self.number(one.into(), 8);
            self.code("0"); // unused
        }

        /// A byte tree with one leaf, whose code has no bits.
        fn one_byte(&mut self, value: u8) {
            self.code("10");
            self.number(value.into(), 8);
            self.code("0"); // unused
        }

        fn bytes(&self) -> Vec<u8> {
            let byte = |bits: &[bool]| {
                let bit = |(i, &on): (usize, &bool)| u8::from(on) << i;
                bits.iter().enumerate().map(bit).sum()
            };
            self.bits.chunks(8).map(byte).collect()
        }
    }

    /// A word tree without values.
    const NO_TREE: &str = "0";

    /// A file with these trees and frames (what each holds, its bytes).
    fn movie(
        size: (u32, u32),
        time: i32,
        sound: u32,
        trees: &Writer,
        frames: &[(u8, Vec<u8>)],
    ) -> Vec<u8> {
        let trees = trees.bytes();
        let mut header = [0u32; 26];
        header[0] = u32::from_le_bytes(*b"SMK2");
        (header[1], header[2]) = size;
        header[3] = frames.len() as u32;
        header[4] = time.cast_unsigned();
        header[13] = trees.len() as u32;
        header[18] = sound;
        let mut file: Vec<u8> = header.iter().flat_map(|n| n.to_le_bytes()).collect();
        let padded = |frame: &[u8]| frame.len().next_multiple_of(4);
        for (_, frame) in frames {
            file.extend((padded(frame) as u32 | 1).to_le_bytes());
        }
        file.extend(frames.iter().map(|(kind, _)| kind));
        file.extend(trees);
        for (_, frame) in frames {
            file.extend(frame);
            file.resize(file.len() + padded(frame) - frame.len(), 0);
        }
        file
    }

    fn pixels(movie: &Movie) -> Vec<u8> {
        movie.picture().pixels.iter().map(|p| p.unwrap()).collect()
    }

    #[test]
    fn bits_come_lowest_first() {
        let mut bits = Bits::new(&[0b0000_0110, 0xAB, 0xCD]);
        assert_eq!(
            [bits.bit(), bits.bit(), bits.bit()],
            [Ok(false), Ok(true), Ok(true)]
        );
        bits.at = 8;
        assert_eq!(bits.word(), Ok(0xCDAB));
        assert!(bits.bit().is_err());
    }

    #[test]
    fn a_tree_is_read_from_the_root_down() {
        // Branch(leaf 7, Branch(leaf 8, leaf 9)).
        let mut w = Writer::default();
        w.code("10");
        w.number(7, 8);
        w.code("10");
        w.number(8, 8);
        w.code("0");
        w.number(9, 8);
        w.code("0 10 11 0".replace(' ', "").as_str());
        let bytes = w.bytes();
        let mut bits = Bits::new(&bytes);
        let tree = Tree::read(&mut bits, Bits::byte).unwrap();
        let values: Vec<u8> = (0..4).map(|_| tree.next(&mut bits).unwrap()).collect();
        assert_eq!(values, [7, 8, 9, 7]);
        // A tree that never ends is an error.
        assert!(Tree::read(&mut Bits::new(&[0xFF; 100]), Bits::byte).is_err());
    }

    #[test]
    fn a_word_tree_knows_its_latest_values() {
        let mut w = Writer::default();
        w.code("1");
        w.two_bytes(1, 2); // low bytes
        w.one_byte(0); // high bytes
        // The markers: 2 is the one before the latest.
        for marker in [100, 2, 101] {
            w.number(marker, 16);
        }
        // Leaf 1 (its low byte's code: 0) and leaf 2 (1).
        w.code("1 00 01 0".replace(' ', "").as_str());
        w.code("0111");
        let bytes = w.bytes();
        let mut bits = Bits::new(&bytes);
        let mut tree = WordTree::read(&mut bits).unwrap();
        let mut next = || tree.next(&mut bits).unwrap();
        // 1, then what was before: 0; then before that: 1; then 0.
        assert_eq!([next(), next(), next(), next()], [1, 0, 1, 0]);
    }

    #[test]
    fn block_runs() {
        assert_eq!(block_run(0), (Change::TwoColors, 1));
        assert_eq!(block_run(58 << 2 | 1), (Change::AllPixels, 59));
        assert_eq!(block_run(59 << 2 | 2), (Change::Nothing, 128));
        assert_eq!(block_run(0x2A00 | 63 << 2 | 3), (Change::Fill(0x2A), 2048));
    }

    #[test]
    fn colors_stay_move_or_are_new() {
        let mut old = Palette::grayscale();
        old.colors[9] = [1, 2, 3];
        // 2 stay, 2 from number 9 on, a new one, the other 251 stay.
        let changes = [0x81, 0x41, 9, 63, 32, 1, 0x80 | 127, 0x80 | 122];
        let new = new_colors(&old, &changes).unwrap();
        assert_eq!(
            new.colors[..6],
            [[0; 3], [1; 3], [1, 2, 3], [10; 3], [255, 130, 4], [5; 3]]
        );
        assert_eq!(new.colors[255], [255; 3]);
        assert!(new_colors(&old, &changes[..4]).is_err());
        assert!(
            new_colors(&old, &[0x7F, 250]).is_err(),
            "colors past the end"
        );
    }

    /// One word tree whose values all have this high byte, and the low
    /// bytes with the codes 0 and 1.
    fn word_tree(w: &mut Writer, low: [u8; 2], high: u8) {
        w.code("1");
        w.two_bytes(low[0], low[1]);
        w.one_byte(high);
        for marker in [0xFFFD, 0xFFFE, 0xFFFF] {
            w.number(marker, 16);
        }
        w.code("100010"); // leaf `low[0]`, leaf `low[1]`, unused
    }

    #[test]
    fn frames_change_the_picture() {
        // Patterns, color pairs, pixels and block types.
        let mut trees = Writer::default();
        word_tree(&mut trees, [0x21, 0x84], 0x18);
        word_tree(&mut trees, [5, 6], 7);
        word_tree(&mut trees, [1, 2], 3);
        // Two colors for one block; all pixels for one block.
        word_tree(&mut trees, [0, 1], 0);
        let mut first = Writer::default();
        first.code("0"); // two colors:
        first.code("0"); // pair 5 and 7
        first.code("1"); // pattern 0x1884
        first.code("1"); // all pixels:
        first.code("01 01 11 00".replace(' ', "").as_str());
        // Only the first block again, the other way round.
        let mut second = Writer::default();
        second.code("0 1 0".replace(' ', "").as_str());
        second.code("0 1 0".replace(' ', "").as_str());
        let mut colors = vec![3, 63, 0, 0];
        colors.extend([0x80 | 127, 0x80 | 126, 0, 0, 0, 0, 0, 0]);
        colors.extend(first.bytes());
        let frames = [(NEW_COLORS, colors), (0, second.bytes())];
        let mut movie = Movie::parse(movie((8, 4), -6666, 0, &trees, &frames)).unwrap();
        assert_eq!(movie.frame_time(), Duration::from_micros(66_660));
        assert_eq!((movie.frame_count(), movie.position()), (2, 0));
        assert!(movie.sound().unwrap().is_none());

        assert!(movie.next_frame().unwrap());
        assert_eq!(movie.palette().colors[..2], [[255, 0, 0], [0; 3]]);
        // The pattern's lowest bit is the top left pixel.
        #[rustfmt::skip]
        assert_eq!(pixels(&movie), [
            5, 5, 7, 5,  2, 3, 1, 3,
            5, 5, 5, 7,  2, 3, 1, 3,
            5, 5, 5, 7,  2, 3, 2, 3,
            7, 5, 5, 5,  1, 3, 1, 3,
        ]);
        assert!(movie.next_frame().unwrap());
        #[rustfmt::skip]
        assert_eq!(pixels(&movie), [
            7, 6, 6, 6,  7, 6, 6, 6,
            6, 7, 6, 6,  6, 7, 6, 6,
            6, 6, 6, 7,  6, 6, 6, 7,
            7, 6, 6, 6,  7, 6, 6, 6,
        ]);
        assert!(!movie.next_frame().unwrap(), "the end");
        movie.rewind();
        assert!(movie.next_frame().unwrap());
        assert_eq!(pixels(&movie)[..4], [5, 5, 7, 5]);
    }

    /// A movie of one block that stays, with this sound in its only frame.
    fn with_sound(rate: u32, size: u32, sound: &Writer) -> Vec<u8> {
        let mut trees = Writer::default();
        trees.code(&NO_TREE.repeat(4));
        let packed = sound.bytes();
        let mut frame = (packed.len() as u32 + 8).to_le_bytes().to_vec();
        frame.extend(size.to_le_bytes());
        frame.extend(packed);
        movie((4, 4), 100, rate, &trees, &[(FIRST_TRACK, frame)])
    }

    #[test]
    fn stereo_sound_is_made_of_differences() {
        let mut w = Writer::default();
        w.code("111"); // there is sound, stereo, 16-bit
        w.two_bytes(0, 1); // left, low bytes
        w.two_bytes(0, 0x10); // left, high bytes
        w.one_byte(0xFF); // right: always 0xFFFF, so one less
        w.one_byte(0xFF);
        // First samples, high byte first: right 0x8000, left 0x0100.
        for byte in [0x80, 0, 1, 0] {
            w.number(byte, 8);
        }
        // Left twice: 0x0001 more, then 0x1000 more.
        w.code("1001");
        let rate = SOUND_PACKED | SOUND_THERE | SOUND_16_BIT | SOUND_STEREO | 22050;
        let movie = Movie::parse(with_sound(rate, 12, &w)).unwrap();
        let wav = movie.sound().unwrap().unwrap();
        assert_eq!((wav.sample_rate, wav.channels), (22050, 2));
        let samples: Vec<i32> = wav.samples.iter().map(|s| (s * 32768.0) as i32).collect();
        // The right one wraps around.
        assert_eq!(samples, [0x100, -0x8000, 0x101, 0x7FFF, 0x1101, 0x7FFE]);
    }

    #[test]
    fn eight_bit_sound_counts_from_zero() {
        let mut w = Writer::default();
        w.code("100"); // there is sound, mono, 8-bit
        w.two_bytes(1, 0x40);
        w.number(0x80, 8);
        w.code("011");
        let rate = SOUND_PACKED | SOUND_THERE | 11025;
        let movie = Movie::parse(with_sound(rate, 4, &w)).unwrap();
        let wav = movie.sound().unwrap().unwrap();
        assert_eq!((wav.sample_rate, wav.channels), (11025, 1));
        // 0x80 is silence; 0x80 + 1 + 0x40 + 0x40 wraps around to 1.
        assert_eq!(
            wav.samples,
            [0.0, 1.0 / 128.0, 65.0 / 128.0, -127.0 / 128.0]
        );
    }

    #[test]
    fn broken_files_are_errors() {
        let mut trees = Writer::default();
        trees.code(&NO_TREE.repeat(4));
        let good = movie((8, 4), 100, 0, &trees, &[(0, vec![0; 8])]);
        assert!(Movie::parse(good.clone()).unwrap().next_frame().is_ok());
        for length in 0..good.len() {
            assert!(Movie::parse(good[..length].to_vec()).is_err(), "{length}");
        }
        let mut odd = good.clone();
        odd[WIDTH] = 7;
        assert!(Movie::parse(odd).is_err());
        let mut many = good;
        many[FRAMES..FRAMES + 4].fill(0xFF);
        assert!(Movie::parse(many).is_err());
    }
}
