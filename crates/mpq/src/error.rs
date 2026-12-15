//! The error type of this crate.

use std::fmt;

/// Everything that can go wrong while reading an MPQ archive.
#[derive(Debug)]
pub enum MpqError {
    /// Reading from the file failed.
    Io(std::io::Error),
    /// No MPQ header was found: this isn't an MPQ archive.
    NotAnArchive,
    /// The archive (or one file in it) contains impossible values.
    Corrupt(String),
    /// The archive uses a feature Diablo 1 doesn't need and we don't support.
    Unsupported(String),
    /// There is no file with this name in the archive.
    FileNotFound(String),
}

impl fmt::Display for MpqError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MpqError::Io(err) => write!(f, "I/O error: {err}"),
            MpqError::NotAnArchive => write!(f, "not an MPQ archive (no MPQ header found)"),
            MpqError::Corrupt(what) => write!(f, "corrupt archive: {what}"),
            MpqError::Unsupported(what) => write!(f, "unsupported MPQ feature: {what}"),
            MpqError::FileNotFound(name) => write!(f, "file not found in archive: {name}"),
        }
    }
}

impl std::error::Error for MpqError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MpqError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for MpqError {
    fn from(err: std::io::Error) -> Self {
        MpqError::Io(err)
    }
}

/// Shorthand for results of this crate.
pub type Result<T> = std::result::Result<T, MpqError>;
