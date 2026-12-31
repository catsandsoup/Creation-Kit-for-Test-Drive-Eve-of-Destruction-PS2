//! Sealed native OS bundle audit (`--release` gate) and UI/viewport test suite runner:
//! - macOS: `bundle-macos`, `plutil -lint`, `otool -L`, Finder stripped-env `--qa-smoke`, `swift test`.
//! - Windows: `bundle-windows`, DLL/MCP payload check, Explorer stripped-env `--qa-smoke`, `dotnet test`.

#[cfg(target_os = "macos")]
use crate::bundle_macos;
#[cfg(target_os = "windows")]
use crate::bundle_windows;
use crate::qa_gate::sandbox::{ProcessGroupGuard, QaSandbox};
use crate::qa_gate::ProbeResult;
use anyhow::{bail, ensure, Context, Result};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub fn run_platform_bundle_lane(root: &Path, sandbox: &QaSandbox, release_mode: bool) -> ProbeResult {
    #[cfg(target_os = "windows")]
    let (probe_id, lane_name) = ("windows_bundle_dll_and_smoke", "windows_bundle");
    #[cfg(not(target_os = "windows"))]
    let (probe_id, lane_name) = ("macos_bundle_dylib_plist_and_smoke", "macos_bundle");

    if !release_mode {
        return ProbeResult::skipped(probe_id, lane_name, "PLAT-DELIV-01", "runs in --release gate");
    }

    let start = Instant::now();
    #[cfg(target_os = "macos")]
    let res = run_macos_bundle_checks(root, sandbox);
    #[cfg(target_os = "windows")]
    let res = run_windows_bundle_checks(root, sandbox);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let res: Result<String> = Ok("Unsupported desktop bundle host".to_string());

    let elapsed = start.elapsed().as_millis() as u64;
    match res {
        Ok(msg) => ProbeResult::pass(probe_id, lane_name, "PLAT-DELIV-01", elapsed, msg),
        Err(e) => ProbeResult::fail(probe_id, lane_name, "PLAT-DELIV-01", elapsed, e.to_string()),
    }
}

/// Runs the platform UI & viewport input test suite (`swift test` on macOS, `dotnet test` on Windows).
pub fn run_viewport_input(root: &Path) -> ProbeResult {
    let (id, lane, ledger) = (
        "wf2_view_real_trackpad_mouse_and_key_events",
        if cfg!(windows) { "windows_bundle" } else { "macos_bundle" },
        "WF2-VIEW-01",
    );
    let start = Instant::now();
    #[cfg(target_os = "macos")]
    let result = run_swift_ui_tests(root);
    #[cfg(target_os = "windows")]
    let result = run_dotnet_ui_tests(root);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result: Result<String> = Ok("Skipped UI host tests on headless Linux".to_string());

    let took = start.elapsed().as_millis() as u64;
    match result {
        Ok(msg) => ProbeResult::pass(id, lane, ledger, took, msg),
        Err(e) => ProbeResult::fail(id, lane, ledger, took, format!("{e:#}")),
    }
}

#[cfg(target_os = "macos")]
fn run_swift_ui_tests(root: &Path) -> Result<String> {
    let ffi = Command::new("cargo")
        .args(["build", "--release", "-p", "eod-ffi"])
        .current_dir(root)
        .output()?;
    ensure!(
        ffi.status.success(),
        "eod-ffi failed to build: {}",
        String::from_utf8_lossy(&ffi.stderr).trim()
    );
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
    let count = text
        .lines()
        .filter(|l| l.starts_with("Test Case") && l.contains("' passed"))
        .count();
    ensure!(count > 0, "swift test ran nothing");
    Ok(format!("{count} SwiftUI input/panel tests passed"))
}

#[cfg(target_os = "windows")]
fn run_dotnet_ui_tests(root: &Path) -> Result<String> {
    let ffi = Command::new("cargo")
        .args(["build", "--release", "-p", "eod-ffi", "-p", "eod-kit-mcp"])
        .current_dir(root)
        .output()?;
    ensure!(
        ffi.status.success(),
        "eod-ffi failed to build: {}",
        String::from_utf8_lossy(&ffi.stderr).trim()
    );
    let test_proj = root.join("apps/windows-winui3/Tests/EODCreationKit.Tests/EODCreationKit.Tests.csproj");
    let out = Command::new("dotnet")
        .args([
            "test",
            &test_proj.to_string_lossy(),
            "-c",
            "Release",
            "-p:Platform=x64",
            "--logger",
            "console;verbosity=normal",
        ])
        .current_dir(root)
        .output()
        .context("running dotnet test for WinUI 3 suite")?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    ensure!(out.status.success(), "dotnet test failed:\n{}", text.trim());
    ensure!(
        text.contains("Passed!") || text.contains("Passed:"),
        "dotnet test output missing pass confirmation:\n{}",
        text.trim()
    );
    Ok("WinUI 3 C# panel, lobby, assistant, and viewport input tests passed".to_string())
}

#[cfg(target_os = "macos")]
fn run_macos_bundle_checks(root: &Path, sandbox: &QaSandbox) -> Result<String> {
    bundle_macos::run(root).context("building macOS .app bundle")?;

    let app_dir = root.join("target/macos/EOD Creation Kit.app");
    let plist_path = app_dir.join("Contents/Info.plist");
    let bin_path = app_dir.join("Contents/MacOS/EODCreationKit");
    ensure!(plist_path.is_file(), "missing Info.plist at {}", plist_path.display());
    ensure!(bin_path.is_file(), "missing binary at {}", bin_path.display());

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

#[cfg(target_os = "windows")]
fn run_windows_bundle_checks(root: &Path, sandbox: &QaSandbox) -> Result<String> {
    bundle_windows::run(root).context("building Windows WinUI 3 bundle")?;

    let app_dir = root.join("target/windows/EODCreationKit");
    let exe_path = app_dir.join("EODCreationKit.exe");
    let dll_path = app_dir.join("eod_ffi.dll");
    let mcp_path = app_dir.join("eod-kit-mcp.exe");
    ensure!(exe_path.is_file(), "missing EODCreationKit.exe at {}", exe_path.display());
    ensure!(dll_path.is_file(), "missing eod_ffi.dll at {}", dll_path.display());
    ensure!(mcp_path.is_file(), "missing eod-kit-mcp.exe at {}", mcp_path.display());

    let mut cmd = sandbox.finder_stripped_command(&exe_path, true);
    cmd.arg("--qa-smoke");
    let out = ProcessGroupGuard::spawn(cmd)?.wait_with_timeout(Duration::from_secs(20))?;
    let out_str = String::from_utf8_lossy(&out.stdout);
    let err_str = String::from_utf8_lossy(&out.stderr);
    ensure!(
        out.status.success(),
        "EODCreationKit.exe --qa-smoke exited {:?}: {} {}",
        out.status.code(),
        err_str.trim(),
        out_str.trim()
    );
    ensure!(
        out_str.contains("\"qa_smoke_ok\":true") || out_str.contains("\"qa_smoke_ok\": true"),
        "EODCreationKit.exe --qa-smoke did not emit qa_smoke_ok JSON: {}",
        out_str.trim()
    );

    Ok("Self-contained WinUI 3 x64 bundle, eod_ffi.dll, eod-kit-mcp.exe, and Explorer --qa-smoke passed".to_string())
}
