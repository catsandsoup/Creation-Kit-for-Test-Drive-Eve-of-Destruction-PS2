//! Auto-detection of the local `eod-recomp` installation and retail EOD disc folder.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Detected paths for the user's local `eod-recomp` game install and retail disc folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetailInstallStatus {
    pub disc_dir: Option<PathBuf>,
    pub disc_valid: bool,
    pub eod_binary: Option<PathBuf>,
    pub cache_dir: PathBuf,
    pub trk_count: usize,
    pub car_count: usize,
    pub res_count: usize,
}

/// Auto-detects `eod-recomp`'s retail disc folder and binary without bundling the game.
pub fn detect_retail_install(explicit_disc_dir: Option<&Path>) -> RetailInstallStatus {
    let disc_dir = resolve_disc_dir(explicit_disc_dir);
    let (disc_valid, trk_count, car_count, res_count) = match &disc_dir {
        Some(dir) => inspect_disc_dir(dir),
        None => (false, 0, 0, 0),
    };
    let eod_binary = detect_eod_binary();
    let cache_dir = default_kit_cache_dir();

    RetailInstallStatus {
        disc_dir,
        disc_valid,
        eod_binary,
        cache_dir,
        trk_count,
        car_count,
        res_count,
    }
}

/// Returns the default cache directory for the Creation Kit universal retail catalog.
pub fn default_kit_cache_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library/Application Support/EODCreationKit/cache");
    }
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("EODCreationKit/cache");
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("EODCreationKit");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache/EODCreationKit");
    }
    PathBuf::from(".eod-kit-cache")
}

fn resolve_disc_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Ok(env_path) = std::env::var("EOD_DISC_DIR") {
        let p = PathBuf::from(env_path);
        if p.join("DATA").is_dir() {
            return Some(p);
        }
    }

    let mut candidates = Vec::new();
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(&home).join("Library/Application Support/TDEODRecomp/disc"));
    }
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        candidates.push(PathBuf::from(appdata).join("TDEODRecomp/disc"));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(&home).join(".local/share/TDEODRecomp/disc"));
    }

    candidates.into_iter().find(|c| c.join("DATA").is_dir())
}

fn inspect_disc_dir(disc_dir: &Path) -> (bool, usize, usize, usize) {
    let data = disc_dir.join("DATA");
    if !data.is_dir() {
        return (false, 0, 0, 0);
    }
    let trk = count_ext(&data.join("TRACKS"), "trk");
    let car = count_ext(&data.join("CAR"), "car");
    let res = count_ext(&data.join("RES"), "res");
    (trk > 0, trk, car, res)
}

fn count_ext(dir: &Path, ext_lower: &str) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.filter_map(Result::ok)
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case(ext_lower))
        })
        .count()
}

/// Where the kit remembers which game build to run.
pub fn chosen_game_file() -> PathBuf {
    let cache = default_kit_cache_dir();
    cache.parent().unwrap_or(&cache).join("game_path.txt")
}

/// Remembers the game build to run. `None` goes back to finding the installed game.
///
/// A plain program is copied next to `file` and run from there. macOS asks the player for permission
/// whenever something in Documents, Downloads or on the Desktop is opened, and asks again after every
/// new build, so the kit must never run a game from those folders.
pub fn choose_game(file: &Path, game: Option<&Path>) -> std::io::Result<()> {
    match game {
        Some(path) if !path.exists() => Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("there is no game at {}", path.display()),
        )),
        Some(path) => {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut game = path.canonicalize()?;
            if game.is_file() {
                let dir = file.parent().unwrap_or(Path::new(".")).join("game");
                std::fs::create_dir_all(&dir)?;
                let bin_name = if cfg!(windows) { "eod.exe" } else { "eod" };
                let own = dir.canonicalize()?.join(bin_name);
                if own != game {
                    // Renamed into place: a running copy keeps its old file.
                    let fresh = dir.join(format!("eod.{}.new", std::process::id()));
                    std::fs::copy(&game, &fresh)?;
                    std::fs::rename(&fresh, &own)?;
                }
                game = own;
            }
            std::fs::write(file, game.to_string_lossy().as_bytes())
        }
        None if file.exists() => std::fs::remove_file(file),
        None => Ok(()),
    }
}

/// The remembered game, unless it has since been moved or deleted.
pub fn read_chosen_game(file: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(std::fs::read_to_string(file).ok()?.trim());
    (path.is_absolute() && path.exists()).then_some(path)
}

fn detect_eod_binary() -> Option<PathBuf> {
    if let Ok(env_bin) = std::env::var("EOD_BIN") {
        let p = PathBuf::from(env_bin);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(p) = read_chosen_game(&chosen_game_file()) {
        return Some(p);
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![PathBuf::from("/Applications/Eve of Destruction.app")];
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(&home).join("Applications/Eve of Destruction.app"));
        }
        return candidates.into_iter().find(|p| p.exists());
    }
    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(&local).join("Programs/Eve of Destruction/eod.exe"));
            candidates.push(PathBuf::from(&local).join("Eve of Destruction/eod.exe"));
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            candidates.push(PathBuf::from(pf).join("Eve of Destruction/eod.exe"));
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("TDEODRecomp/eod.exe"));
        }
        return candidates.into_iter().find(|p| p.is_file());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    None
}
