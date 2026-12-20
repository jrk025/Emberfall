//! # d1-assets
//!
//! The asset manager: finds the game data on disk, reads files from the MPQ
//! archives, decodes them with `d1-formats` and caches the results, so each
//! file is decoded only once. Some data (spoken texts, credits) is read from
//! the original program files next to the archive.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use d1_formats::{
    Dun, FormatError, IndexedImage, LevelCel, MapTile, MegaTiles, Palette, Pcx, PillarFlags,
    Pillars, SpriteKind, SpriteSheet, Translation, copyright, credits, parse_amp, parse_sol,
    spoken_texts,
};
use d1_mpq::{Archive, MpqError};

/// File name of Diablo's main data archive.
pub const DIABDAT_NAME: &str = "DIABDAT.MPQ";
/// DevilutionX's own archive: it has a few files Hellfire keeps in its
/// program (the room of Na-Krul).
pub const DEVILUTIONX_NAME: &str = "devilutionx.mpq";
/// The archives of Hellfire, best first: a file that is in more than one is
/// taken from the first. It needs them all.
pub const HELLFIRE_NAMES: [&str; 4] = ["hfvoice.mpq", "hfmusic.mpq", "hfmonk.mpq", "hellfire.mpq"];
/// The original's program, which has the spoken texts.
const PROGRAM_NAME: &str = "Diablo.exe";
/// Hellfire's program, beside its archives: it has the spoken texts of
/// Hellfire's voices too.
const HELLFIRE_PROGRAM_NAME: &str = "hellfire.exe";
/// The library with its menus, which has the credits.
const MENUS_NAME: &str = "diabloui.dll";

/// Looks for `DIABDAT.MPQ` in `dir`, ignoring upper/lower case. Returns its
/// full path, or `None` if it isn't there.
pub fn find_diabdat(dir: &Path) -> Option<PathBuf> {
    find_file(dir, DIABDAT_NAME)
}

/// Looks for Hellfire's archives next to the `DIABDAT.MPQ` in `dir`: in the
/// same folder, in a `hellfire` folder inside it, or in the folder above (the
/// GOG edition keeps its Diablo in `dx`). `None` if any of them is missing.
pub fn find_hellfire(dir: &Path) -> Option<Vec<PathBuf>> {
    let beside = dir.join("..").join("hellfire");
    let folders = [dir.to_path_buf(), dir.join("hellfire"), beside];
    let all_in = |folder: &PathBuf| {
        let archives = HELLFIRE_NAMES.iter().map(|name| find_file(folder, name));
        archives.collect::<Option<Vec<_>>>()
    };
    folders.iter().find_map(all_in)
}

/// Looks for DevilutionX's own archive next to `DIABDAT.MPQ`, in the
/// Hellfire folders and in a `dx` folder beside them. Links to a Hellfire
/// folder are followed (the GOG edition keeps its Diablo in `dx`).
pub fn find_devilutionx(dir: &Path) -> Option<PathBuf> {
    let mut folders = vec![
        dir.to_path_buf(),
        dir.join("hellfire"),
        dir.join("..").join("hellfire"),
        dir.join("..").join("dx"),
    ];
    for hellfire in [dir.join("hellfire"), dir.join("..").join("hellfire")] {
        if let Ok(real) = std::fs::canonicalize(&hellfire)
            && let Some(above) = real.parent()
        {
            folders.extend([real.clone(), above.to_path_buf(), above.join("dx")]);
        }
    }
    folders
        .iter()
        .find_map(|folder| find_file(folder, DEVILUTIONX_NAME))
}

/// Whether the original's program is in `dir`. This only looks at the names
/// of the files there.
pub fn has_program(dir: &Path) -> bool {
    find_file(dir, PROGRAM_NAME).is_some()
}

/// The file `wanted` in the folder `dir`, ignoring upper/lower case.
fn find_file(dir: &Path, wanted: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten() // skip entries that couldn't be read
        .map(|entry| entry.path())
        .find(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        })
}

/// The folders to search for `DIABDAT.MPQ` when none is given, best first:
/// the program's own folder (`exe`), then the `current` one, and the `assets`
/// folder inside each.
pub fn usual_folders(exe: Option<&Path>, current: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for dir in exe.and_then(Path::parent).into_iter().chain([current]) {
        for dir in [dir.to_path_buf(), dir.join("assets")] {
            if !folders.contains(&dir) {
                folders.push(dir);
            }
        }
    }
    folders
}

/// Something went wrong loading an asset.
#[derive(Debug)]
pub enum AssetError {
    /// `DIABDAT.MPQ` isn't in the given folder.
    ArchiveMissing(PathBuf),
    /// Hellfire's archives aren't there.
    HellfireMissing(PathBuf),
    /// The archive couldn't be read.
    Archive(MpqError),
    /// A file was read but couldn't be decoded.
    Decode {
        /// The file's name.
        name: String,
        /// What was wrong with it.
        error: FormatError,
    },
    /// A sprite's width couldn't be inferred and none was given.
    UnknownWidth(String),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::ArchiveMissing(dir) => write!(
                f,
                "{DIABDAT_NAME} not found in {} — copy it there from your Diablo installation",
                dir.display()
            ),
            AssetError::HellfireMissing(dir) => write!(
                f,
                "Hellfire needs {} in {} or a folder called hellfire there",
                HELLFIRE_NAMES.join(", "),
                dir.display()
            ),
            AssetError::Archive(e) => write!(f, "{e}"),
            AssetError::Decode { name, error } => write!(f, "{name}: {error}"),
            AssetError::UnknownWidth(name) => write!(f, "{name}: sprite width unknown"),
        }
    }
}

impl std::error::Error for AssetError {}

impl From<MpqError> for AssetError {
    fn from(e: MpqError) -> Self {
        AssetError::Archive(e)
    }
}

/// Shorthand for results of this crate.
pub type Result<T> = std::result::Result<T, AssetError>;

/// A fully decoded sprite file: every frame of every group as an image.
#[derive(Debug, Clone)]
pub struct Animation {
    /// `groups[g][f]` is frame `f` of group `g` (for example `g` = direction).
    pub groups: Vec<Vec<IndexedImage>>,
}

impl Animation {
    /// Number of frames per group (taken from the first group).
    pub fn frame_count(&self) -> usize {
        self.groups.first().map_or(0, Vec::len)
    }

    /// Frame `frame` of group `group`, with both numbers wrapped around, so
    /// any animation counter can be passed in.
    pub fn frame(&self, group: usize, frame: usize) -> Option<&IndexedImage> {
        let frames = self.groups.get(group % self.groups.len().max(1))?;
        frames.get(frame % frames.len().max(1))
    }
}

/// Loads and caches game assets from `DIABDAT.MPQ`, and Hellfire's if it is
/// what is played.
pub struct Assets {
    /// All archives, best first; Diablo's is the last.
    archives: Vec<Archive<BufReader<File>>>,
    palettes: HashMap<String, Arc<Palette>>,
    animations: HashMap<String, Arc<Animation>>,
    images: HashMap<String, Arc<Pcx>>,
    /// The folder the archive is in.
    folder: PathBuf,
    /// The folder Hellfire's archives are in, in a Hellfire game.
    hellfire_folder: Option<PathBuf>,
    /// What is said in each voice file, once someone has asked.
    spoken: Option<HashMap<String, String>>,
}

/// The error for a file that was read but couldn't be decoded.
fn decode_error(name: &str, error: FormatError) -> AssetError {
    AssetError::Decode {
        name: name.to_string(),
        error,
    }
}

/// Cache key: names are case-insensitive and `/` equals `\`.
fn key(name: &str) -> String {
    name.to_ascii_lowercase().replace('/', "\\")
}

/// Reads `name`, a file of the original in `folder`, and gets something
/// `out` of it.
fn read_from<T>(
    folder: &Path,
    name: &str,
    out: impl Fn(&[u8]) -> std::result::Result<T, FormatError>,
) -> std::result::Result<T, String> {
    let path =
        find_file(folder, name).ok_or_else(|| format!("{name} is not in {}", folder.display()))?;
    let failed = |e: &dyn fmt::Display| format!("{}: {e}", path.display());
    let bytes = std::fs::read(&path).map_err(|e| failed(&e))?;
    out(&bytes).map_err(|e| failed(&e))
}

impl Assets {
    /// Opens `DIABDAT.MPQ` from the folder `assets_dir`.
    pub fn open(assets_dir: &Path) -> Result<Assets> {
        Assets::open_all(assets_dir, Vec::new())
    }

    /// The same with Hellfire's archives (see [`find_hellfire`]).
    pub fn open_hellfire(assets_dir: &Path) -> Result<Assets> {
        let archives = find_hellfire(assets_dir)
            .ok_or_else(|| AssetError::HellfireMissing(assets_dir.to_path_buf()))?;
        let folder = archives
            .first()
            .and_then(|a| a.parent())
            .map(Path::to_path_buf);
        let mut assets = Assets::open_all(assets_dir, archives)?;
        assets.hellfire_folder = folder;
        if let Some(extra) = find_devilutionx(assets_dir) {
            assets.add_last(&extra)?;
        }
        Ok(assets)
    }

    /// Opens one more archive, read only when no other has the file.
    pub fn add_last(&mut self, path: &Path) -> Result<()> {
        self.archives.push(Archive::open(path)?);
        Ok(())
    }

    fn open_all(assets_dir: &Path, mut paths: Vec<PathBuf>) -> Result<Assets> {
        let diablo = find_diabdat(assets_dir)
            .ok_or_else(|| AssetError::ArchiveMissing(assets_dir.to_path_buf()))?;
        paths.push(diablo);
        let archives = paths.iter().map(Archive::open);
        Ok(Assets {
            archives: archives.collect::<std::result::Result<_, _>>()?,
            palettes: HashMap::new(),
            animations: HashMap::new(),
            images: HashMap::new(),
            folder: assets_dir.to_path_buf(),
            hellfire_folder: None,
            spoken: None,
        })
    }

    /// Reads `name`, a file of the original next to the archive, and gets
    /// something `out` of it.
    fn beside<T>(
        &self,
        name: &str,
        out: impl Fn(&[u8]) -> std::result::Result<T, FormatError>,
    ) -> std::result::Result<T, String> {
        read_from(&self.folder, name, out)
    }

    /// The text spoken in the voice file `voice`, read from the original
    /// program. `None` if there is none or the program isn't found. In a
    /// Hellfire game `hellfire.exe` is read first.
    pub fn spoken_text(&mut self, voice: &str) -> Option<&str> {
        if self.spoken.is_none() {
            let mut texts = HashMap::new();
            if let Some(folder) = &self.hellfire_folder {
                match read_from(folder, HELLFIRE_PROGRAM_NAME, spoken_texts) {
                    Ok(found) => texts = found,
                    Err(e) => log::warn!("no original Hellfire dialogue, only summaries: {e}"),
                }
            }
            match self.beside(PROGRAM_NAME, spoken_texts) {
                Ok(found) => {
                    for (file, text) in found {
                        texts.entry(file).or_insert(text);
                    }
                }
                Err(e) if texts.is_empty() => {
                    log::warn!("no original dialogue, only summaries: {e}");
                }
                Err(_) => {}
            }
            self.spoken = Some(texts);
        }
        let texts = self.spoken.as_ref()?;
        texts.get(&key(voice)).map(String::as_str)
    }

    /// The lines of the original's credits; names start with a tab.
    pub fn credits(&self) -> std::result::Result<Vec<String>, String> {
        self.beside(MENUS_NAME, credits)
    }

    /// The copyright line of the original's title screen.
    pub fn copyright(&self) -> std::result::Result<String, String> {
        self.beside(MENUS_NAME, copyright)
    }

    /// True if these are Hellfire's as well.
    pub fn have_hellfire(&self) -> bool {
        self.archives.len() > 1
    }

    /// Reads a file's raw bytes (not cached).
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        let last = self.archives.len() - 1;
        let first = self.archives.iter().position(|a| a.contains(name));
        Ok(self.archives[first.unwrap_or(last)].read_file(name)?)
    }

    /// A palette (`.pal`).
    pub fn palette(&mut self, name: &str) -> Result<Arc<Palette>> {
        if let Some(cached) = self.palettes.get(&key(name)) {
            return Ok(cached.clone());
        }
        let data = self.read(name)?;
        let palette = Arc::new(Palette::parse(&data).map_err(|error| AssetError::Decode {
            name: name.to_string(),
            error,
        })?);
        self.palettes.insert(key(name), palette.clone());
        Ok(palette)
    }

    /// A color translation table (`.trn`), for example a monster variant's colors.
    /// Not cached: it's 256 bytes and only needed while loading.
    pub fn translation(&mut self, name: &str) -> Result<Translation> {
        let data = self.read(name)?;
        Translation::parse(&data).map_err(|error| AssetError::Decode {
            name: name.to_string(),
            error,
        })
    }

    /// A DUN map file.
    pub fn dun(&mut self, name: &str) -> Result<Dun> {
        let data = self.read(name)?;
        Dun::parse(&data).map_err(|error| decode_error(name, error))
    }

    /// A level CEL file (the 32×32 floor and wall graphics).
    pub fn level_cel(&mut self, name: &str) -> Result<LevelCel> {
        let data = self.read(name)?;
        LevelCel::parse(&data).map_err(|error| decode_error(name, error))
    }

    /// A MIN file with `per_pillar` entries per pillar.
    pub fn pillars(&mut self, name: &str, per_pillar: usize) -> Result<Pillars> {
        let data = self.read(name)?;
        Pillars::parse(&data, per_pillar).map_err(|error| decode_error(name, error))
    }

    /// A TIL file.
    pub fn mega_tiles(&mut self, name: &str) -> Result<MegaTiles> {
        let data = self.read(name)?;
        MegaTiles::parse(&data).map_err(|error| decode_error(name, error))
    }

    /// A SOL file: the properties of each pillar.
    pub fn pillar_flags(&mut self, name: &str) -> Result<Vec<PillarFlags>> {
        Ok(parse_sol(&self.read(name)?))
    }

    /// An AMP file: how each tile looks on the automap.
    pub fn map_tiles(&mut self, name: &str) -> Result<Vec<MapTile>> {
        Ok(parse_amp(&self.read(name)?))
    }

    /// A PCX image with its palette.
    pub fn pcx(&mut self, name: &str) -> Result<Arc<Pcx>> {
        if let Some(cached) = self.images.get(&key(name)) {
            return Ok(cached.clone());
        }
        let data = self.read(name)?;
        let pcx = Arc::new(Pcx::parse(&data).map_err(|error| AssetError::Decode {
            name: name.to_string(),
            error,
        })?);
        self.images.insert(key(name), pcx.clone());
        Ok(pcx)
    }

    /// A sprite file (`.cel` / `.cl2`), fully decoded. `width` is the frame
    /// width from the game's tables; with `None` it is guessed from the data.
    pub fn animation(&mut self, name: &str, width: Option<u32>) -> Result<Arc<Animation>> {
        if let Some(cached) = self.animations.get(&key(name)) {
            return Ok(cached.clone());
        }
        let decode_error = |error| AssetError::Decode {
            name: name.to_string(),
            error,
        };
        let data = self.read(name)?;
        let sheet =
            SpriteSheet::parse(&data, SpriteKind::from_file_name(name)).map_err(decode_error)?;

        let mut groups = Vec::with_capacity(sheet.group_count());
        for g in 0..sheet.group_count() {
            let group_width = width.or_else(|| sheet.infer_group_width(g));
            let mut frames = Vec::with_capacity(sheet.frame_count(g));
            for f in 0..sheet.frame_count(g) {
                let frame_width = width
                    .or_else(|| sheet.infer_frame_width(g, f))
                    .or(group_width)
                    .ok_or_else(|| AssetError::UnknownWidth(name.to_string()))?;
                frames.push(
                    sheet
                        .decode_frame(g, f, frame_width)
                        .map_err(decode_error)?,
                );
            }
            groups.push(frames);
        }
        let animation = Arc::new(Animation { groups });
        self.animations.insert(key(name), animation.clone());
        Ok(animation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a fresh, empty temporary folder for one test.
    fn temp_dir(test_name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("d1-assets-test-{test_name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_archive_with_any_capitalization() {
        let dir = temp_dir("caps");
        std::fs::write(dir.join("DiabDat.mpq"), b"dummy").unwrap();
        let found = find_diabdat(&dir).expect("should find the archive");
        assert_eq!(found.file_name().unwrap(), "DiabDat.mpq");
    }

    #[test]
    fn missing_archive_returns_none() {
        let dir = temp_dir("missing");
        std::fs::write(dir.join("other.mpq"), b"dummy").unwrap();
        assert_eq!(find_diabdat(&dir), None);
        assert_eq!(find_diabdat(&dir.join("does-not-exist")), None);
        assert!(matches!(
            Assets::open(&dir),
            Err(AssetError::ArchiveMissing(_))
        ));
    }

    #[test]
    fn hellfire_is_found_beside_diablo() {
        let dir = temp_dir("hellfire");
        let (dx, hellfire) = (dir.join("dx"), dir.join("hellfire"));
        for folder in [&dx, &hellfire] {
            std::fs::create_dir_all(folder).unwrap();
        }
        for name in &HELLFIRE_NAMES[1..] {
            std::fs::write(hellfire.join(name), b"dummy").unwrap();
        }
        assert_eq!(find_hellfire(&dir), None, "one is missing");
        std::fs::write(hellfire.join("HFVOICE.MPQ"), b"dummy").unwrap();
        for from in [&dir, &dx, &hellfire] {
            assert_eq!(find_hellfire(from).unwrap().len(), 4);
        }
        assert!(matches!(
            Assets::open_hellfire(&temp_dir("no-hellfire")),
            Err(AssetError::HellfireMissing(_))
        ));
    }

    /// Skipped without Hellfire's archives in `assets` or `assets/hellfire`.
    #[test]
    fn hellfires_files_come_before_diablos() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let (Ok(mut hellfire), Ok(mut diablo)) = (Assets::open_hellfire(&dir), Assets::open(&dir))
        else {
            eprintln!("skipping: no Hellfire");
            return;
        };
        assert!(hellfire.have_hellfire() && !diablo.have_hellfire());
        let town = "levels\\towndata\\town.pal";
        assert_eq!(hellfire.read(town).unwrap(), diablo.read(town).unwrap());
        for only_there in [
            "nlevels\\towndata\\town.cel",
            "music\\dlvlf.wav",
            "sfx\\monk\\monk01.wav",
        ] {
            assert!(hellfire.read(only_there).is_ok(), "{only_there}");
            assert!(diablo.read(only_there).is_err(), "{only_there}");
        }
        let inventory = "data\\inv\\objcurs.cel";
        assert_eq!(
            hellfire.read(inventory).unwrap(),
            diablo.read(inventory).unwrap()
        );
    }

    #[test]
    fn cache_keys_ignore_case_and_slashes() {
        assert_eq!(
            key("Levels/TownData/Town.PAL"),
            "levels\\towndata\\town.pal"
        );
    }

    /// Tests against the real archive; skipped when it's missing (for example on CI).
    fn real_assets() -> Option<Assets> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        match Assets::open(&dir) {
            Ok(assets) => Some(assets),
            Err(_) => {
                eprintln!("skipping: assets/DIABDAT.MPQ not found");
                None
            }
        }
    }

    #[test]
    fn loads_and_caches_real_assets() {
        let Some(mut assets) = real_assets() else {
            return;
        };
        let a = assets.palette("levels\\towndata\\town.pal").unwrap();
        let b = assets.palette("LEVELS/TOWNDATA/TOWN.PAL").unwrap();
        assert!(Arc::ptr_eq(&a, &b), "second request comes from the cache");

        let walk = assets
            .animation("monsters\\zombie\\zombiew.cl2", None)
            .unwrap();
        assert_eq!(walk.groups.len(), 8);
        assert_eq!(walk.frame_count(), 24);
        assert_eq!(walk.frame(0, 0).unwrap().width, 128);
        // Frame numbers wrap around.
        assert_eq!(walk.frame(9, 25), walk.frame(1, 1));

        assert!(assets.animation("no\\such\\file.cl2", None).is_err());
    }

    #[test]
    fn the_programs_own_folder_comes_first() {
        let (game, here) = (Path::new("game"), Path::new("here"));
        let exe = game.join("Emberfall.exe");
        assert_eq!(
            usual_folders(Some(&exe), here),
            [
                game.to_path_buf(),
                game.join("assets"),
                here.to_path_buf(),
                here.join("assets")
            ]
        );
        assert_eq!(usual_folders(Some(&exe), game).len(), 2, "no folder twice");
        assert_eq!(usual_folders(None, here).len(), 2);
    }
}
