//! Platform launch helpers for `EodSupervisor` (macOS MoltenVK/Vulkan env injection,
//! `.app` bundle executable resolution, and `EOD_DIRECT_START` track normalization).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

pub(crate) fn inject_macos_vulkan_env(cmd: &mut Command, bin_path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let mut icd_candidates = vec![
            PathBuf::from("/opt/homebrew/opt/molten-vk/etc/vulkan/icd.d/MoltenVK_icd.json"),
            PathBuf::from("/usr/local/opt/molten-vk/etc/vulkan/icd.d/MoltenVK_icd.json"),
        ];
        if bin_path.is_dir() && bin_path.extension().and_then(|s| s.to_str()) == Some("app") {
            icd_candidates.insert(
                0,
                bin_path.join("Contents/Resources/vulkan/icd.d/MoltenVK_icd.json"),
            );
        }
        if std::env::var_os("VK_DRIVER_FILES").is_none() {
            if let Some(icd) = icd_candidates.into_iter().find(|p| p.is_file()) {
                cmd.env("VK_DRIVER_FILES", &icd);
                if std::env::var_os("VK_ICD_FILENAMES").is_none() {
                    cmd.env("VK_ICD_FILENAMES", &icd);
                }
            }
        }

        let lib_candidates = [
            "/opt/homebrew/opt/vulkan-loader/lib",
            "/opt/homebrew/opt/molten-vk/lib",
            "/opt/homebrew/opt/sdl3/lib",
            "/usr/local/opt/vulkan-loader/lib",
            "/usr/local/opt/molten-vk/lib",
            "/usr/local/opt/sdl3/lib",
        ];
        let mut dirs: Vec<String> = lib_candidates
            .iter()
            .filter(|p| Path::new(p).is_dir())
            .map(|p| (*p).to_string())
            .collect();
        if let Ok(existing) = std::env::var("DYLD_FALLBACK_LIBRARY_PATH") {
            if !existing.is_empty() {
                dirs.push(existing);
            }
        }
        if !dirs.is_empty() {
            cmd.env("DYLD_FALLBACK_LIBRARY_PATH", dirs.join(":"));
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (cmd, bin_path);
}

/// Names the files of one game: a program may run several.
pub(crate) fn session_name() -> String {
    static GAMES: AtomicU32 = AtomicU32::new(0);
    format!("{}_{}", std::process::id(), GAMES.fetch_add(1, Ordering::Relaxed))
}

pub(crate) fn default_input_socket_path(name: &str) -> PathBuf {
    if cfg!(unix) {
        PathBuf::from(format!("/tmp/eod_ck_in_{name}.sock"))
    } else {
        PathBuf::from(format!("eod_ck_in_{name}.sock"))
    }
}

/// Pictures of sessions that ended without cleaning up. A running game writes its file all the time.
pub(crate) fn remove_old_pictures(dir: &Path, now: SystemTime) {
    const UNUSED: Duration = Duration::from_secs(24 * 3600);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = name.strip_prefix("live_frame_").and_then(|n| n.strip_suffix(".shm"));
        if !ours.is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit() || b == b'_')) {
            continue;
        }
        let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if age.is_some_and(|a| a > UNUSED) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn resolve_executable_in_bundle(path: &Path) -> PathBuf {
    if path.is_dir() && path.extension().and_then(|s| s.to_str()) == Some("app") {
        let macos_dir = path.join("Contents/MacOS");
        if let Ok(rd) = fs::read_dir(&macos_dir) {
            if let Some(exe) = rd.filter_map(Result::ok).find(|e| e.path().is_file()) {
                return exe.path();
            }
        }
    }
    path.to_path_buf()
}

pub(crate) fn resolve_working_dir(bin_path: &Path, exe_path: &Path) -> PathBuf {
    // For `<repo>/build/eod`, run from `<repo>` so `SLUS_209.10` / `config/` resolve cleanly.
    if let Some(parent) = exe_path.parent() {
        if parent
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.starts_with("build"))
        {
            if let Some(repo_root) = parent.parent() {
                return repo_root.to_path_buf();
            }
        }
        return parent.to_path_buf();
    }
    bin_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
}

/// What the game should boot straight into so the editor shows the right track. Every retail
/// archive name works as a track name; Home Base has no race of its own, so it opens on a derby.
pub(crate) fn direct_start(environment: &str) -> String {
    let env = environment.trim().to_ascii_uppercase();
    let track = if env.is_empty() { "EMPTYT_1" } else { env.as_str() };
    format!("mode=action;track={track};event={};car=1;paint=0;ai=8;humans=1", event_for(track))
}

/// The kind of race a track is opened with.
pub(crate) fn event_for(track: &str) -> &'static str {
    if track == "HOMEBASE" { "Demolition Derby" } else { "No-Rules Race" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_old_pictures_of_the_kit_are_removed() {
        let dir = std::env::temp_dir().join(format!("eod_old_pictures_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let names = ["live_frame_12_0.shm", "live_frame_notes.shm", "game_path.txt"];
        for n in names {
            fs::write(dir.join(n), b"x").unwrap();
        }
        remove_old_pictures(&dir, SystemTime::now());
        assert!(names.iter().all(|n| dir.join(n).exists()), "a picture in use was removed");
        remove_old_pictures(&dir, SystemTime::now() + Duration::from_secs(25 * 3600));
        assert_eq!(names.map(|n| dir.join(n).exists()), [false, true, true]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn direct_start_keeps_the_project_track() {
        assert!(direct_start("AFTON").contains("track=AFTON;event=No-Rules Race"));
        assert!(direct_start("homebase").contains("track=HOMEBASE;event=Demolition Derby"));
        assert!(direct_start("SPRING_1").contains("track=SPRING_1;"));
        assert!(direct_start("").contains("track=EMPTYT_1;"));
    }
}
