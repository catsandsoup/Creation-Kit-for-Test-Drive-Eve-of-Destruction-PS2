//! Isolated QA sandbox: private `TempDir`, ephemeral loopback port, Finder stripped-env,
//! and POSIX process-group RAII guard (`ProcessGroupGuard`) preventing orphan `eod` leaks.

use anyhow::{bail, Context, Result};
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

#[cfg(unix)]
extern "C" {
    fn setpgid(pid: i32, pgid: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

pub struct QaSandbox {
    _root: TempDir,
    pub projects_dir: PathBuf,
    pub trash_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub fake_home: PathBuf,
}

impl QaSandbox {
    pub fn new() -> Result<Self> {
        let root = tempfile::Builder::new()
            .prefix("eod_qa_gate_")
            .tempdir()
            .context("creating QA sandbox TempDir")?;
        let base = root.path();
        let projects_dir = base.join("projects");
        let trash_dir = base.join("trash");
        let cache_dir = base.join("cache");
        let fake_home = base.join("fake_home");
        for d in [&projects_dir, &trash_dir, &cache_dir, &fake_home] {
            fs::create_dir_all(d)?;
        }
        Ok(Self {
            _root: root,
            projects_dir,
            trash_dir,
            cache_dir,
            fake_home,
        })
    }

    /// Picks a guaranteed-free localhost TCP port so `qa-gate` never collides with port `47777`.
    pub fn pick_ephemeral_port() -> Result<u16> {
        let listener =
            TcpListener::bind("127.0.0.1:0").context("binding ephemeral QA loopback port")?;
        let port = listener.local_addr()?.port();
        drop(listener);
        Ok(port)
    }

    /// Builds a `Command` simulating a real macOS Finder / Windows Explorer app launch:
    /// stripped environment (no Homebrew/Cargo/dev PATH leaks) and neutral working directory.
    pub fn finder_stripped_command(&self, exe: &Path, use_real_home: bool) -> Command {
        let mut cmd = Command::new(exe);
        #[cfg(unix)]
        {
            cmd.current_dir("/").env_clear();
            let home = if use_real_home {
                std::env::var("HOME").unwrap_or_else(|_| self.fake_home.display().to_string())
            } else {
                self.fake_home.display().to_string()
            };
            let user = std::env::var("USER").unwrap_or_else(|_| "qa".to_string());
            let tmpdir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string());

            cmd.env("HOME", home)
                .env("USER", &user)
                .env("LOGNAME", &user)
                .env("TMPDIR", tmpdir)
                .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
                .env("LANG", "en_US.UTF-8");
        }
        #[cfg(windows)]
        {
            let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
            cmd.current_dir(&sys_root).env_clear();
            let profile = if use_real_home {
                std::env::var("USERPROFILE").unwrap_or_else(|_| self.fake_home.display().to_string())
            } else {
                self.fake_home.display().to_string()
            };
            let appdata = if use_real_home {
                std::env::var("APPDATA")
                    .unwrap_or_else(|_| Path::new(&profile).join("AppData/Roaming").display().to_string())
            } else {
                self.fake_home.join("AppData/Roaming").display().to_string()
            };
            let local_appdata = if use_real_home {
                std::env::var("LOCALAPPDATA")
                    .unwrap_or_else(|_| Path::new(&profile).join("AppData/Local").display().to_string())
            } else {
                self.fake_home.join("AppData/Local").display().to_string()
            };
            let temp = std::env::temp_dir().display().to_string();
            cmd.env("SystemRoot", &sys_root)
                .env("WINDIR", &sys_root)
                .env("USERPROFILE", &profile)
                .env("HOME", &profile)
                .env("APPDATA", appdata)
                .env("LOCALAPPDATA", local_appdata)
                .env("TEMP", &temp)
                .env("TMP", &temp)
                .env("PATH", format!(r"{sys_root}\System32;{sys_root}"));
        }
        cmd
    }
}

/// Spawns a child in its own POSIX process group and guarantees `SIGTERM -> SIGKILL` to `-pgid`
/// on Drop or timeout so no orphan `eod` process can survive `qa-gate`.
pub struct ProcessGroupGuard {
    child: Option<Child>,
    pgid: i32,
}

impl ProcessGroupGuard {
    pub fn spawn(mut cmd: Command) -> Result<Self> {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // SAFETY: `setpgid(0, 0)` is async-signal-safe per POSIX.
            unsafe {
                cmd.pre_exec(|| {
                    setpgid(0, 0);
                    Ok(())
                });
            }
        }

        let child = cmd.spawn().context("spawning process-group child")?;
        let pgid = child.id() as i32;
        Ok(Self {
            child: Some(child),
            pgid,
        })
    }

    pub fn wait_with_timeout(mut self, timeout: Duration) -> Result<Output> {
        let start = Instant::now();
        loop {
            let Some(child) = self.child.as_mut() else {
                bail!("child already consumed");
            };
            if child.try_wait()?.is_some() {
                let child = self.child.take().unwrap();
                return child.wait_with_output().context("reading child output");
            }
            if start.elapsed() >= timeout {
                self.terminate_group();
                bail!("process timed out after {:.1}s", timeout.as_secs_f32());
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn terminate_group(&mut self) {
        #[cfg(unix)]
        if self.pgid > 0 {
            unsafe {
                let _ = kill(-self.pgid, 15); // SIGTERM
            }
            let deadline = Instant::now() + Duration::from_millis(250);
            while Instant::now() < deadline {
                if let Some(child) = self.child.as_mut() {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                }
                thread::sleep(Duration::from_millis(25));
            }
            unsafe {
                let _ = kill(-self.pgid, 9); // SIGKILL
            }
        }
        #[cfg(windows)]
        if self.pgid > 0 {
            let _ = Command::new("taskkill")
                .args(["/PID", &self.pgid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        if self.child.is_some() {
            self.terminate_group();
        }
    }
}
