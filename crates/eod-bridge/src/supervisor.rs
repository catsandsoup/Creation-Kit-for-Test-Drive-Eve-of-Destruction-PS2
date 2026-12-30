//! Isolated `eod-recomp` process supervisor with MoltenVK env injection, bounded stderr capture,
//! crash detection, and 1-click Relaunch & Re-sync.

use crate::frame_stream::{parse_eodf_header, ViewportSurfaceDescriptor, EODF_MAX_HEIGHT, EODF_HEADER_SIZE, EODF_MAX_WIDTH};
use crate::input_socket::EditorInputSender;
use crate::lobby::{Lobby, LobbyStage, LobbyStatus};
use crate::launch_env::{
    direct_start, inject_macos_vulkan_env, remove_old_pictures, resolve_executable_in_bundle,
    resolve_working_dir, session_name,
};
use crate::live_link::{
    FreecamStreamer, LiveLinkClient, SimMode, DEFAULT_LIVE_PORT,
};
use crate::world_query::{game_view, GameLink};
use eod_formats::{default_kit_cache_dir, detect_retail_install};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::net::TcpListener;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_pos: Option<[f32; 3]>,
    #[serde(default)]
    pub stderr_tail: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// The online lobby this game is in, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lobby: Option<LobbyStatus>,
}

/// Manages an optional supervised `eod` child process alongside Live Link TCP control.
pub struct EodSupervisor {
    port: u16,
    pub(crate) sim_mode: SimMode,
    child: Option<Child>,
    eod_binary: Option<PathBuf>,
    disc_dir: Option<PathBuf>,
    frame_stream_path: PathBuf,
    input_sender: Option<EditorInputSender>,
    live_client: Arc<Mutex<LiveLinkClient>>,
    freecam_streamer: FreecamStreamer,
    freecam_auto_enabled: bool,
    /// Track the running game was started on.
    environment: String,
    iosurface_id: Option<u32>,
    crashed: bool,
    exit_code: Option<i32>,
    stderr_ring: Arc<Mutex<VecDeque<String>>>,
    last_error: Option<String>,
    /// When the status last looked at the picture stream, and the picture number it saw.
    last_picture: Option<(Instant, u64)>,
    pub(crate) lobby: Option<Lobby>,
}

impl Default for EodSupervisor {
    fn default() -> Self {
        Self::new(DEFAULT_LIVE_PORT)
    }
}

impl EodSupervisor {
    pub fn new(port: u16) -> Self {
        let install = detect_retail_install(None);
        let name = session_name();
        let shm_path = default_kit_cache_dir()
            .parent()
            .unwrap_or(&install.cache_dir)
            .join(format!("live_frame_{name}.shm"));
        let input_path = PathBuf::from(format!("/tmp/eod_ck_in_{name}.sock"));
        let input_sender = EditorInputSender::new(input_path).ok();
        let live_client = Arc::new(Mutex::new(LiveLinkClient::new(port)));
        let freecam_streamer = FreecamStreamer::start(Arc::clone(&live_client));
        Self {
            port,
            sim_mode: SimMode::EditPaused,
            child: None,
            eod_binary: install.eod_binary,
            disc_dir: install.disc_dir,
            frame_stream_path: shm_path,
            input_sender,
            live_client,
            freecam_streamer,
            freecam_auto_enabled: false,
            environment: String::new(),
            iosurface_id: None,
            crashed: false,
            exit_code: None,
            stderr_ring: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_STDERR_LINES))),
            last_error: None,
            last_picture: None,
            lobby: None,
        }
    }

    /// Connects to an already-running `eod` Live Link server, or launches `eod` with
    /// macOS MoltenVK/Vulkan env vars, `EOD_DIRECT_START`, `EOD_LIVE_PORT`, and `EOD_EDITOR_FRAME_STREAM`.
    pub fn connect_or_launch(&mut self, environment: &str) -> Result<LiveSessionStatus, String> {
        self.crashed = false;
        self.exit_code = None;
        self.last_error = None;

        // Keep our running game if it is already on this track; otherwise start it over there.
        if let Some(child) = self.child.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                if self.environment == environment {
                    return Ok(self.poll_status());
                }
                self.stop();
            }
        }
        // Another game may already listen on this port. Its picture is not ours to show and its
        // race is not ours to edit, so take a free port instead.
        if TcpListener::bind(("127.0.0.1", self.port)).is_err() {
            self.port = TcpListener::bind(("127.0.0.1", 0))
                .and_then(|l| l.local_addr())
                .map_err(|e| e.to_string())?
                .port();
        }
        if let Ok(mut cli) = self.live_client.lock() {
            *cli = LiveLinkClient::new(self.port);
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
            remove_old_pictures(parent, SystemTime::now());
        }
        // `eod-recomp` opens EOD_EDITOR_FRAME_STREAM with O_CREAT | O_EXCL, so clear stale file.
        let _ = fs::remove_file(&self.frame_stream_path);
        if let Some(ref sender) = self.input_sender {
            let _ = fs::remove_file(sender.path());
        }
        self.freecam_auto_enabled = false;

        self.environment = environment.to_string();

        let mut cmd = Command::new(&exe_path);
        cmd.current_dir(&work_dir)
            .env("EOD_LIVE_PORT", self.port.to_string())
            .env("EOD_EDITOR_FRAME_STREAM", &self.frame_stream_path)
            // The game quits by itself when this process is gone.
            .env("EOD_EDITOR_PID", std::process::id().to_string())
            .env("EOD_CRASH_SERVER", "off")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        // A lobby is opened from the game's menu; it starts the race itself.
        if self.lobby.is_none() {
            cmd.env("EOD_DIRECT_START", direct_start(environment));
        }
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
    pub fn relaunch_and_resync(&mut self, environment: &str) -> Result<LiveSessionStatus, String> {
        self.stop();
        self.connect_or_launch(environment)
    }

    /// Switches between `edit_live`, `edit_paused`, and `drive` (`F4` toggle).
    pub fn set_sim_mode(&mut self, mode: SimMode) -> Result<LiveSessionStatus, String> {
        let mode = self.allowed_mode(mode);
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
        self.freecam_auto_enabled = mode != SimMode::Drive;
        self.last_error = None;
        Ok(self.poll_status())
    }

    /// Queries live car positions/velocities (`race.cars`) for AI car grabbing.
    pub fn query_race_cars(&self) -> Result<Vec<crate::live_cars::LiveCarState>, String> {
        let mut cli = self
            .live_client
            .lock()
            .map_err(|_| "live client lock poisoned".to_string())?;
        cli.query_race_cars(Duration::from_millis(120))
            .map_err(|e| e.to_string())
    }

    /// Moves/grabs/throws a live AI or player car (`car.pose`).
    pub fn set_car_pose(
        &self,
        slot: u32,
        pos: [f32; 3],
        vel: Option<[f32; 3]>,
        zero_vel: bool,
    ) -> Result<(), String> {
        let mut cli = self
            .live_client
            .lock()
            .map_err(|_| "live client lock poisoned".to_string())?;
        cli.set_car_pose(slot, pos, vel, zero_vel, Duration::from_millis(80))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Triggers `inspect.click` at viewport pixel `(x, y)` on live `eod`.
    pub fn inspect_click(&self, x: i32, y: i32) -> Result<serde_json::Value, String> {
        let mut cli = self
            .live_client
            .lock()
            .map_err(|_| "live client lock poisoned".to_string())?;
        cli.inspect_click(x, y, Duration::from_millis(200))
            .map_err(|e| e.to_string())
    }

    /// The connection to the game, for queries that must not wait on this supervisor.
    pub fn game_link(&self) -> GameLink {
        Arc::clone(&self.live_client)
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

    /// An online race never stops for one player, and a guest is there to drive.
    pub(crate) fn allowed_mode(&self, mode: SimMode) -> SimMode {
        match &self.lobby {
            Some(lobby) if !lobby.is_host() => SimMode::Drive,
            Some(_) if mode == SimMode::EditPaused => SimMode::EditLive,
            _ => mode,
        }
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
                        // `status` reads "exit status: 1" or "signal: 11 (SIGSEGV)".
                        let detail = last_line.map(|line| format!(": {line}")).unwrap_or_default();
                        self.last_error = Some(format!("The game stopped unexpectedly ({status}){detail}"));
                    }
                    self.child = None;
                }
                Ok(None) => process_running = true,
                Err(e) => {
                    self.last_error = Some(e.to_string());
                }
            }
        }

        if process_running {
            if let (Some(lobby), Ok(mut client)) = (self.lobby.as_mut(), self.live_client.lock()) {
                lobby.poll(&mut client);
            }
        }
        let lobby = self.lobby.as_ref().map(|l| l.status().clone());
        // Between races there is no track to edit, and the next one starts with the game's own camera.
        let racing = lobby.as_ref().is_none_or(|l| l.stage == LobbyStage::Racing);
        self.freecam_auto_enabled &= racing;

        let fps = self.pictures_per_second();
        let frame_time_ms = if fps > 0.0 { 1000.0 / fps } else { 0.0 };
        let (connected, renderer_backend, map_name, camera_pos) = {
            let telemetry_res = self
                .live_client
                .lock()
                .ok()
                .map(|mut cli| cli.query_world_telemetry(Duration::from_millis(120)));
            match telemetry_res {
                Some(Ok(t)) => {
                    self.crashed = false;
                    // Take over the camera once the track is on screen; pausing earlier would stop
                    // the game from loading it.
                    let ready = racing && game_view(&self.live_client).is_ok();
                    if ready && self.sim_mode != SimMode::Drive && !self.freecam_auto_enabled {
                        if let Ok(mut cli) = self.live_client.lock() {
                            self.freecam_auto_enabled =
                                cli.apply_sim_mode(self.sim_mode, Duration::from_millis(400)).is_ok();
                        }
                    }
                    // Until the game has let go of its own camera, edits would show in a moving race.
                    let ready = ready && (self.sim_mode == SimMode::Drive || self.freecam_auto_enabled);
                    (ready, t.renderer_backend, t.map_name, t.camera_pos)
                }
                _ => (false, "plume_vulkan".to_string(), String::new(), None),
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
            camera_pos,
            stderr_tail,
            last_error: self.last_error.clone(),
            lobby,
        }
    }

    /// How fast new pictures arrive, measured between two status checks.
    fn pictures_per_second(&mut self) -> f32 {
        let mut header = [0u8; EODF_HEADER_SIZE];
        let number = fs::File::open(&self.frame_stream_path)
            .and_then(|mut f| f.read_exact(&mut header))
            .ok()
            .and_then(|()| parse_eodf_header(&header).ok())
            .map(|h| h.sequence);
        let now = number.map(|n| (Instant::now(), n));
        let before = std::mem::replace(&mut self.last_picture, now);
        match (before, now) {
            (Some((t0, a)), Some((t1, b))) if b >= a => (b - a) as f32 / (t1 - t0).as_secs_f32().max(1e-3),
            _ => 0.0,
        }
    }

    /// Where the game leaves its finished pictures.
    pub fn frame_stream_path(&self) -> &std::path::Path {
        &self.frame_stream_path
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
