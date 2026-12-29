//! Sealed macOS `.app` bundle audit (`--release` gate): `bundle-macos`, `plutil -lint`,
//! `otool -L` zero-Homebrew/user-path check, and Finder stripped-env `--qa-smoke` boot.

use crate::bundle_macos;
use crate::qa_gate::sandbox::{ProcessGroupGuard, QaSandbox};
use crate::qa_gate::ProbeResult;
use anyhow::{bail, ensure, Context, Result};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub fn run_macos_bundle_lane(root: &Path, sandbox: &QaSandbox, release_mode: bool) -> ProbeResult {
    if !release_mode {
        return ProbeResult::skipped(
            "macos_bundle_dylib_plist_and_smoke",
            "macos_bundle",
            "PLAT-DELIV-01",
            "runs in --release gate",
        );
    }

    let start = Instant::now();
    let res = run_bundle_checks(root, sandbox);
    let elapsed = start.elapsed().as_millis() as u64;
    match res {
        Ok(msg) => ProbeResult::pass(
            "macos_bundle_dylib_plist_and_smoke",
            "macos_bundle",
            "PLAT-DELIV-01",
            elapsed,
            msg,
        ),
        Err(e) => ProbeResult::fail(
            "macos_bundle_dylib_plist_and_smoke",
            "macos_bundle",
            "PLAT-DELIV-01",
            elapsed,
            e.to_string(),
        ),
    }
}

/// Feeds real AppKit scroll, pinch, mouse and key events to the app's own picture view.
pub fn run_viewport_input(root: &Path) -> ProbeResult {
    let (id, lane, ledger) = ("wf2_view_real_trackpad_mouse_and_key_events", "macos_bundle", "WF2-VIEW-01");
    let start = Instant::now();
    let run = || -> Result<String> {
        let ffi = Command::new("cargo").args(["build", "--release", "-p", "eod-ffi"]).current_dir(root).output()?;
        ensure!(ffi.status.success(), "eod-ffi failed to build: {}", String::from_utf8_lossy(&ffi.stderr).trim());
        // Outside the repository: Finder marks bundles in Documents and codesign then refuses them.
        let out = Command::new("swift")
            .args(["test", "--scratch-path"])
            .arg(std::env::temp_dir().join("eod-kit-swift-tests"))
            .current_dir(root.join("apps/macos-swiftui"))
            .output()
            .context("running swift test")?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        let wrong: Vec<&str> = text.lines().filter(|l| l.contains("error:")).collect();
        ensure!(out.status.success(), "swift test failed: {}", wrong.join("\n"));
        let count = text.lines().filter(|l| l.starts_with("Test Case") && l.contains("' passed")).count();
        ensure!(count > 0, "swift test ran nothing");
        Ok(format!("{count} input tests passed"))
    };
    let result = run();
    let took = start.elapsed().as_millis() as u64;
    match result {
        Ok(msg) => ProbeResult::pass(id, lane, ledger, took, msg),
        Err(e) => ProbeResult::fail(id, lane, ledger, took, format!("{e:#}")),
    }
}

fn run_bundle_checks(root: &Path, sandbox: &QaSandbox) -> Result<String> {
    bundle_macos::run(root).context("building macOS .app bundle")?;

    let app_dir = root.join("target/macos/EOD Creation Kit.app");
    let plist_path = app_dir.join("Contents/Info.plist");
    let bin_path = app_dir.join("Contents/MacOS/EODCreationKit");
    ensure!(plist_path.is_file(), "missing Info.plist at {}", plist_path.display());
    ensure!(bin_path.is_file(), "missing binary at {}", bin_path.display());

    // 1. Validate Info.plist syntax via `plutil -lint`.
    let plutil = Command::new("/usr/bin/plutil")
        .args(["-lint"])
        .arg(&plist_path)
        .output()
        .context("running plutil -lint")?;
    ensure!(
        plutil.status.success(),
        "plutil -lint failed: {}",
        String::from_utf8_lossy(&plutil.stderr).trim()
    );

    // 2. Audit linked dylibs via `otool -L`: ban /opt/homebrew, /usr/local, and /Users paths.
    let otool = Command::new("/usr/bin/otool")
        .args(["-L"])
        .arg(&bin_path)
        .output()
        .context("running otool -L")?;
    ensure!(otool.status.success(), "otool -L failed");
    let stdout = String::from_utf8_lossy(&otool.stdout);
    let mut bad_libs = Vec::new();
    for line in stdout.lines().skip(1) {
        let lib = line.split_whitespace().next().unwrap_or("");
        if lib.is_empty() {
            continue;
        }
        let allowed = lib.starts_with("/System/Library/")
            || lib.starts_with("/usr/lib/")
            || lib.starts_with("@rpath/")
            || lib.starts_with("@executable_path/")
            || lib.starts_with("@loader_path/");
        if !allowed {
            bad_libs.push(lib.to_string());
        }
    }
    if !bad_libs.is_empty() {
        bail!("forbidden non-system dylib links in EODCreationKit: {:?}", bad_libs);
    }

    // 3. Launch real `.app` binary with `--qa-smoke` under exact Finder stripped env (`cwd = "/"`).
    let mut cmd = sandbox.finder_stripped_command(&bin_path, true);
    cmd.arg("--qa-smoke");
    let out = ProcessGroupGuard::spawn(cmd)?.wait_with_timeout(Duration::from_secs(10))?;
    let out_str = String::from_utf8_lossy(&out.stdout);
    let err_str = String::from_utf8_lossy(&out.stderr);
    ensure!(
        out.status.success(),
        "EODCreationKit --qa-smoke exited {:?}: {} {}",
        out.status.code(),
        err_str.trim(),
        out_str.trim()
    );
    ensure!(
        out_str.contains("\"qa_smoke_ok\":true") || out_str.contains("\"qa_smoke_ok\": true"),
        "EODCreationKit --qa-smoke did not emit qa_smoke_ok JSON: {}",
        out_str.trim()
    );

    Ok("Info.plist valid, otool -L clean (0 Homebrew/user dylibs), Finder --qa-smoke passed".to_string())
}
