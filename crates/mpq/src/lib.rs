//! # d1-mpq
//!
//! Reads MPQ archives, the files that hold all of Diablo's game data
//! (`DIABDAT.MPQ`), and writes small ones for saved games. The format is
//! described in `docs/mechanics/mpq.md` and `docs/mechanics/pkware-dcl.md`.
//!
//! ```no_run
//! let mut archive = d1_mpq::Archive::open("assets/DIABDAT.MPQ")?;
//! let palette = archive.read_file("levels\\towndata\\town.pal")?;
//! assert_eq!(palette.len(), 768);
//! # Ok::<(), d1_mpq::MpqError>(())
//! ```
//!
//! Module overview:
//! * [`crypto`] — name hashing and decryption
//! * [`tables`] — the header and the hash/block table entries
//! * [`explode`] — PKWARE DCL decompression
//! * [`write_archive`] — small archives like Diablo's saved games
//! * [`Archive`] — finds and reads files

mod archive;
mod bunzip;
pub mod crypto;
mod error;
pub mod explode;
pub mod tables;
mod writer;

pub use archive::{Archive, FileInfo};
pub use error::{MpqError, Result};
pub use writer::write_archive;
