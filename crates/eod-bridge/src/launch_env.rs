//! Platform launch helpers for `EodSupervisor` (macOS MoltenVK/Vulkan env injection,
//! `.app` bundle executable resolution, and `EOD_DIRECT_START` track normalization).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

pub(crate) fn normalize_direct_start_track(track_name: Option<&str>) -> String {
    let raw = track_name.unwrap_or("Anoka").trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("EMPTYT_1") || raw.eq_ignore_ascii_case("HOMEBASE") {
        return "Anoka".to_string();
    }
    if raw.eq_ignore_ascii_case("SPRING_1") {
        return "Spring Valley".to_string();
    }
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => format!(
            "{}{}",
            first.to_ascii_uppercase(),
            chars.as_str().to_ascii_lowercase()
        ),
        None => "Anoka".to_string(),
    }
}
