//! Finding the original game: Emberfall runs only from the Diablo folder.
//!
//! A folder has the game if `DIABDAT.MPQ` is in it. Emberfall.exe must be in
//! that folder; started anywhere else it refuses to run and says where it
//! belongs. (`--assets DIR` still names the folder, for development.)

use std::path::{Path, PathBuf};

/// Finds the folder with the original game's data: the one this program is
/// in.
pub fn find_game() -> Result<PathBuf, String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot tell where Emberfall.exe is: {e}"))?;
    let dir = exe.parent().unwrap_or(Path::new("."));
    game_in(dir)
}

/// `dir` if it is a Diablo folder, or the message that tells the player to
/// put Emberfall there.
fn game_in(dir: &Path) -> Result<PathBuf, String> {
    if let Some(data) = d1_assets::find_diabdat(dir) {
        log::info!("The original game: {}", data.display());
        return Ok(dir.to_path_buf());
    }
    Err(format!(
        "Emberfall has to be in your Diablo 1 folder.\n\n\
         Put Emberfall.exe into the folder where Diablo is installed (where \
         DIABDAT.MPQ is), and start it from there.\n\n\
         Emberfall is now in:\n  {}",
        dir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn it_runs_only_beside_diabdat() {
        let root = std::env::temp_dir().join(format!("d1-test-{}-search", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("DIABLO.EXE"), "never opened").unwrap();
        let told = game_in(&root).unwrap_err();
        assert!(told.starts_with("Emberfall has to be in your Diablo 1 folder"));
        assert!(told.contains(&root.display().to_string()), "{told}");
        fs::write(root.join("diabdat.mpq"), "").unwrap();
        assert_eq!(game_in(&root), Ok(root.clone()));
        fs::remove_dir_all(&root).unwrap();
    }
}
