//! Isolated `eod-recomp` process supervisor with MoltenVK env injection, bounded stderr capture,
//! crash detection, and 1-click Relaunch & Re-sync.

use crate::frame_stream::{ViewportSurfaceDescriptor, EODF_MAX_HEIGHT, EODF_MAX_WIDTH};
use crate::input_socket::EditorInputSender;
use crate::live_link::{
    FreecamStreamer, LiveLinkClient, SimMode, DEFAULT_LIVE_PORT,
};
use eod_formats::{default_kit_cache_dir, detect_retail_install};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MAX_STDERR_LINES: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSessionStatus {
    pub connected: bool,
    pub process_running: bool,
    pub crashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub sim_mode: SimMode,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eod_binary: Option<PathBuf>,
    pub surface: ViewportSurfaceDescriptor,
    pub fps: f32,
    pub frame_time_ms: f32,
    pub renderer_backend: String,
    pub map_name: String,
    #[serde(default)]
    pub stderr_tail: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// Manages an optional supervised `eod` child process alongside Live Link TCP control.
pub struct EodSupervisor {
    port: u16,
    sim_mode: SimMode,
    child: Option<Child>,
    eod_binary: Option<PathBuf>,
    disc_dir: Option<PathBuf>,
    frame_stream_path: PathBuf,
    input_sender: Option<EditorInputSender>,
    live_client: Arc<Mutex<LiveLinkClient>>,
    freecam_streamer: FreecamStreamer,
    freecam_auto_enabled: bool,
    iosurface_id: Option<u32>,
    crashed: bool,
    exit_code: Option<i32>,
    stderr_ring: Arc<Mutex<VecDeque<String>>>,
    last_error: Option<String>,
}

impl Default for EodSupervisor {
    fn default() -> Self {
        Self::new(DEFAULT_LIVE_PORT)
    }
}

impl EodSupervisor {
    pub fn new(port: u16) -> Self {
        let install = detect_retail_install(None);
        let shm_path = default_kit_cache_dir()
            .parent()
            .unwrap_or(&install.cache_dir)
            .join(format!("live_frame_{}.shm", std::process::id()));
        let input_path = PathBuf::from(format!("/tmp/eod_ck_in_{}.sock", std::process::id()));
        let input_sender = EditorInputSender::new(input_path).ok();
        let live_client = Arc::new(Mutex::new(LiveLinkClient::new(port)));
        let freecam_streamer = FreecamStreamer::start(Arc::clone(&live_client));
        Self {
            port,
            sim_mode: SimMode::EditLive,
            child: None,
            eod_binary: install.eod_binary,
            disc_dir: install.disc_dir,
            frame_stream_path: shm_path,
            input_sender,
            live_client,
            freecam_streamer,
            freecam_auto_enabled: false,
            iosurface_id: None,
            crashed: false,
            exit_code: None,
            stderr_ring: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_STDERR_LINES))),
            last_error: None,
        }
    }

    /// Connects to an already-running `eod` Live Link server, or launches `eod` with
    /// macOS MoltenVK/Vulkan env vars, `EOD_DIRECT_START`, `EOD_LIVE_PORT`, and `EOD_EDITOR_FRAME_STREAM`.
    pub fn connect_or_launch(&mut self, track_name: Option<&str>) -> Result<LiveSessionStatus, String> {
        self.crashed = false;
        self.exit_code = None;
        self.last_error = None;

        // If our supervised child is already running or eod is already listening, return status.
        if let Some(child) = self.child.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return Ok(self.poll_status());
            }
        }
        let already_live = self
            .live_client
            .lock()
            .ok()
            .is_some_and(|mut cli| {
                cli.send_request(&serde_json::json!({ "cmd": "hello" }), Duration::from_millis(200))
                    .is_ok()
            });
        if already_live {
            return Ok(self.poll_status());
        }

        if self.eod_binary.is_none() || self.disc_dir.is_none() {
            let install = detect_retail_install(None);
            if self.eod_binary.is_none() {
                self.eod_binary = install.eod_binary;
            }
            if self.disc_dir.is_none() {
                self.disc_dir = install.disc_dir;
            }
        }
        let Some(bin_path) = self.eod_binary.clone() else {
            let msg = "eod binary not found — install Eve of Destruction or set EOD_BIN".to_string();
            self.last_error = Some(msg.clone());
            return Err(msg);
        };

        if let Ok(mut ring) = self.stderr_ring.lock() {
            ring.clear();
        }

        let exe_path = resolve_executable_in_bundle(&bin_path);
        let work_dir = resolve_working_dir(&bin_path, &exe_path);

        if let Some(parent) = self.frame_stream_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        // `eod-recomp` opens EOD_EDITOR_FRAME_STREAM with O_CREAT | O_EXCL, so clear stale file.
        let _ = fs::remove_file(&self.frame_stream_path);
        if let Some(ref sender) = self.input_sender {
            let _ = fs::remove_file(sender.path());
        }
        self.freecam_auto_enabled = false;

        let direct_track = normalize_direct_start_track(track_name);
        let direct_start = format!(
            "mode=action;track={direct_track};event=No-Rules Race;car=1;paint=0;ai=8;humans=1"
        );

        let mut cmd = Command::new(&exe_path);
        cmd.current_dir(&work_dir)
            .env("EOD_LIVE_PORT", self.port.to_string())
            .env("EOD_EDITOR_FRAME_STREAM", &self.frame_stream_path)
            .env("EOD_DIRECT_START", &direct_start)
            .env("EOD_CRASH_SERVER", "off")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        if let Some(disc) = &self.disc_dir {
            cmd.env("EOD_DISC_DIR", disc);
        }
        if let Some(ref sender) = self.input_sender {
            cmd.env("EOD_EDITOR_INPUT_SOCKET", sender.path());
        }
        inject_macos_vulkan_env(&mut cmd, &bin_path);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to launch `{}`: {e}", exe_path.display()))?;

        if let Some(stderr) = child.stderr.take() {
            let ring = Arc::clone(&self.stderr_ring);
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim().to_string();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(mut guard) = ring.lock() {
                        if guard.len() >= MAX_STDERR_LINES {
                            guard.pop_front();
                        }
                        guard.push_back(trimmed);
                    }
                }
            });
        }

        self.child = Some(child);
        Ok(self.poll_status())
    }

    /// Relaunches `eod` after a crash or exit without touching Creation Kit's scene state.
    pub fn relaunch_and_resync(&mut self, track_name: Option<&str>) -> Result<LiveSessionStatus, String> {
        self.stop();
        self.connect_or_launch(track_name)
    }

    /// Switches between `edit_live`, `edit_paused`, and `drive` (`F4` toggle).
    pub fn set_sim_mode(&mut self, mode: SimMode) -> Result<LiveSessionStatus, String> {
        self.sim_mode = mode;
        if mode != SimMode::Drive {
            let _ = self.send_drive_keys(false, &[]);
        } else {
            self.freecam_streamer.clear_pending();
        }
        let apply_res = self
            .live_client
            .lock()
            .map_err(|_| "live client lock poisoned".to_string())?
            .apply_sim_mode(mode, Duration::from_millis(400));
        if let Err(e) = apply_res {
            self.last_error = Some(e.to_string());
            return Err(e.to_string());
        }
        self.freecam_auto_enabled = mode == SimMode::EditLive;
        self.last_error = None;
        Ok(self.poll_status())
    }

    /// Returns a cloneable, contention-free handle to the single-slot freecam pose coalescer.
    pub fn freecam_handle(&self) -> crate::live_link::FreecamHandle {
        self.freecam_streamer.handle()
    }

    /// Pushes the latest freecam pose into the single-slot coalescing `TCP_NODELAY` streamer.
    /// Non-blocking (<1 µs) — drops stale intermediate poses automatically.
    pub fn stream_freecam_pose(&mut self, pos: [f32; 3], yaw: f32, pitch: f32) -> Result<(), String> {
        if self.sim_mode == SimMode::Drive {
            return Ok(());
        }
        self.freecam_auto_enabled = true;
        self.freecam_streamer
            .push_pose(pos, yaw, pitch)
            .map_err(|e| e.to_string())
    }

    /// Forwards a 33-byte keyboard snapshot to `eod-recomp`'s `EOD_EDITOR_INPUT_SOCKET`.
    pub fn send_drive_keys(&self, focused: bool, vk_keys: &[u8]) -> Result<bool, String> {
        let Some(ref sender) = self.input_sender else {
            return Ok(false);
        };
        let active = focused && self.sim_mode == SimMode::Drive;
        sender
            .send_snapshot(active, if active { vk_keys } else { &[] })
            .map_err(|e| e.to_string())
    }

    /// Polls supervised process health and Live Link telemetry without blocking UI threads.
    pub fn poll_status(&mut self) -> LiveSessionStatus {
        let mut process_running = false;
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.crashed = !status.success();
                    self.exit_code = status.code();
                    let last_line = self
                        .stderr_ring
                        .lock()
                        .ok()
                        .and_then(|r| r.back().cloned());
                    if self.crashed {
                        let detail = match last_line {
                            Some(line) => format!(" (code {:?}): {line}", status.code()),
                            None => format!(" (code {:?})", status.code()),
                        };
                        self.last_error = Some(format!("Game exited unexpectedly{detail}"));
                    }
                    self.child = None;
                }
                Ok(None) => process_running = true,
                Err(e) => {
                    self.last_error = Some(e.to_string());
                }
            }
        }

        let (connected, fps, frame_time_ms, renderer_backend, map_name) = {
            let telemetry_res = self
                .live_client
                .lock()
                .ok()
                .map(|mut cli| cli.query_world_telemetry(Duration::from_millis(120)));
            match telemetry_res {
                Some(Ok(t)) => {
                    self.crashed = false;
                    if self.sim_mode == SimMode::EditLive && !self.freecam_auto_enabled {
                        if let Ok(mut cli) = self.live_client.lock() {
                            if cli.set_freecam(true, None, Duration::from_millis(120)).is_ok() {
                                self.freecam_auto_enabled = true;
                            }
                        }
                    }
                    (true, t.fps, t.frame_time_ms, t.renderer_backend, t.map_name)
                }
                _ => (false, 0.0, 0.0, "plume_vulkan".to_string(), String::new()),
            }
        };

        let stderr_tail = self
            .stderr_ring
            .lock()
            .map(|r| r.iter().cloned().collect())
            .unwrap_or_default();

        let backend = if self.iosurface_id.is_some() {
            "iosurface_metal"
        } else {
            "eodf_mmap"
        };

        LiveSessionStatus {
            connected,
            process_running,
            crashed: self.crashed,
            exit_code: self.exit_code,
            sim_mode: self.sim_mode,
            port: self.port,
            eod_binary: self.eod_binary.clone(),
            surface: ViewportSurfaceDescriptor {
                backend: backend.to_string(),
                iosurface_id: self.iosurface_id,
                frame_stream_path: Some(self.frame_stream_path.clone()),
                width: EODF_MAX_WIDTH,
                height: EODF_MAX_HEIGHT,
            },
            fps,
            frame_time_ms,
            renderer_backend,
            map_name,
            stderr_tail,
            last_error: self.last_error.clone(),
        }
    }

    pub fn stop(&mut self) {
        let _ = self.send_drive_keys(false, &[]);
        self.freecam_streamer.clear_pending();
        if let Ok(mut cli) = self.live_client.lock() {
            cli.disconnect();
        }
        self.freecam_auto_enabled = false;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_file(&self.frame_stream_path);
        if let Some(ref sender) = self.input_sender {
            let _ = fs::remove_file(sender.path());
        }
    }
}

impl Drop for EodSupervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn inject_macos_vulkan_env(cmd: &mut Command, bin_path: &Path) {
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

fn resolve_executable_in_bundle(path: &Path) -> PathBuf {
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

fn resolve_working_dir(bin_path: &Path, exe_path: &Path) -> PathBuf {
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

fn normalize_direct_start_track(track_name: Option<&str>) -> String {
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
