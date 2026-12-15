//! WAV sounds: a RIFF file with a "fmt " chunk (how the samples are
//! stored) and a "data" chunk (the samples). Diablo's sounds are plain
//! PCM: 8-bit (unsigned) or 16-bit (signed, little-endian) samples, one or
//! two channels, mostly at 22050 Hz.

use crate::error::{FormatError, Result};

/// A decoded sound: samples as numbers from -1.0 to 1.0.
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    /// Samples per second (per channel).
    pub sample_rate: u32,
    /// 1 (mono) or 2 (stereo).
    pub channels: u16,
    /// The samples; for stereo, left and right take turns.
    pub samples: Vec<f32>,
}

impl Wav {
    /// Reads a WAV file.
    pub fn parse(bytes: &[u8]) -> Result<Wav> {
        let too_short = || FormatError::TooShort { what: "WAV file" };
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(FormatError::Invalid("not a RIFF WAVE file".into()));
        }
        let mut format = None;
        let mut data = None;
        let mut at = 12;
        // Chunks: a 4-byte name, a 4-byte size, the contents (padded to
        // an even size).
        while at + 8 <= bytes.len() {
            let name = &bytes[at..at + 4];
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            let start = at + 8;
            // Some files claim a bit more data than they hold.
            let end = (start + size).min(bytes.len());
            match name {
                b"fmt " => format = Some(&bytes[start..end]),
                b"data" => data = Some(&bytes[start..end]),
                _ => {}
            }
            at = start + size + (size & 1);
        }
        let format = format.ok_or_else(too_short)?;
        let data = data.ok_or_else(too_short)?;
        if format.len() < 16 {
            return Err(too_short());
        }
        let word = |i: usize| u16::from_le_bytes([format[i], format[i + 1]]);
        let (kind, channels, bits) = (word(0), word(2), word(14));
        let sample_rate = u32::from_le_bytes(format[4..8].try_into().unwrap());
        if kind != 1 {
            return Err(FormatError::Invalid(format!(
                "WAV format {kind} is not PCM"
            )));
        }
        if !(1..=2).contains(&channels) || sample_rate == 0 {
            return Err(FormatError::Invalid(format!(
                "{channels} channels at {sample_rate} Hz"
            )));
        }
        let samples = match bits {
            8 => data
                .iter()
                .map(|&b| (f32::from(b) - 128.0) / 128.0)
                .collect(),
            16 => data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| f32::from(i16::from_le_bytes(p)) / 32768.0)
                .collect(),
            _ => return Err(FormatError::Invalid(format!("{bits}-bit samples"))),
        };
        Ok(Wav {
            sample_rate,
            channels,
            samples,
        })
    }

    /// How long it plays, in seconds.
    pub fn seconds(&self) -> f32 {
        let frames = self.samples.len() / usize::from(self.channels);
        frames as f32 / self.sample_rate as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file with `bits`-bit samples `data`.
    fn wav(channels: u16, bits: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let mut f = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        f.extend(16u32.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(channels.to_le_bytes());
        f.extend(rate.to_le_bytes());
        let block = channels * bits / 8;
        f.extend((rate * u32::from(block)).to_le_bytes());
        f.extend(block.to_le_bytes());
        f.extend(bits.to_le_bytes());
        // An unknown chunk of odd size is skipped with its padding.
        f.extend(b"LIST\x01\0\0\0x\0");
        f.extend(b"data");
        f.extend((data.len() as u32).to_le_bytes());
        f.extend(data);
        f
    }

    #[test]
    fn reads_8_and_16_bit_samples() {
        let w = Wav::parse(&wav(1, 8, 22050, &[128, 255, 0])).unwrap();
        assert_eq!(w.samples, vec![0.0, 127.0 / 128.0, -1.0]);
        assert_eq!(w.sample_rate, 22050);
        let w = Wav::parse(&wav(2, 16, 4, &[0, 0x80, 0xff, 0x7f, 0, 0, 0, 0])).unwrap();
        assert_eq!(w.channels, 2);
        assert_eq!(w.samples, vec![-1.0, 32767.0 / 32768.0, 0.0, 0.0]);
        assert_eq!(w.seconds(), 0.5);
    }

    #[test]
    fn rejects_what_it_cannot_play() {
        assert!(Wav::parse(b"not a wav file").is_err());
        let mut adpcm = wav(1, 4, 22050, &[0; 8]);
        adpcm[20] = 2; // format 2: ADPCM
        assert!(Wav::parse(&adpcm).is_err());
    }
}
