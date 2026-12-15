//! The error type of this crate.

use std::fmt;

/// A file couldn't be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// The data ended before the format said it would.
    TooShort {
        /// What was being read.
        what: &'static str,
    },
    /// The data contains impossible values.
    Invalid(String),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::TooShort { what } => write!(f, "data too short while reading {what}"),
            FormatError::Invalid(why) => write!(f, "invalid data: {why}"),
        }
    }
}

impl std::error::Error for FormatError {}

/// Shorthand for results of this crate.
pub type Result<T> = std::result::Result<T, FormatError>;

/// Reads a little-endian `u32` at `offset`, or fails with `TooShort`.
pub(crate) fn u32_at(bytes: &[u8], offset: usize, what: &'static str) -> Result<u32> {
    bytes
        .get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(FormatError::TooShort { what })
}

/// Reads a little-endian `u16` at `offset`, or fails with `TooShort`.
pub(crate) fn u16_at(bytes: &[u8], offset: usize, what: &'static str) -> Result<u16> {
    bytes
        .get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(FormatError::TooShort { what })
}
