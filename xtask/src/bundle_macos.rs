use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

/// The app's version is the workspace version.
const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>EOD Creation Kit</string>
    <key>CFBundleExecutable</key>
    <string>EODCreationKit</string>
    <key>CFBundleIdentifier</key>
    <string>com.eod.creation-kit</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>EOD Creation Kit</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>@VERSION@</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>15.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
"#;

/// Builds `eod-ffi` (release) + Swift 6 `EODCreationKit` (release) and packages
/// `target/macos/EOD Creation Kit.app` in pure Rust.
pub fn run(root: &Path) -> Result<()> {
    println!("Building the editor core and the assistants' helper (release)...");
    let rust_status = Command::new("cargo")
        .args(["build", "--release", "-p", "eod-ffi", "-p", "eod-kit-mcp"])
        .current_dir(root)
        .status()
        .context("running cargo build --release -p eod-ffi")?;
    if !rust_status.success() {
        bail!("cargo build --release -p eod-ffi failed");
    }

    let swift_pkg_dir = root.join("apps/macos-swiftui");
    println!("Building Swift 6 macOS app (release)...");
    let swift_status = Command::new("swift")
        .args(["build", "-c", "release"])
        .current_dir(&swift_pkg_dir)
        .status()
        .context("running swift build -c release")?;
    if !swift_status.success() {
        bail!("swift build -c release failed");
    }

    let bin_src = swift_pkg_dir.join(".build/release/EODCreationKit");
    if !bin_src.is_file() {
        bail!("expected built Swift executable at {}", bin_src.display());
    }

    let app_dir = root.join("target/macos/EOD Creation Kit.app");
    let contents_dir = app_dir.join("Contents");
    let macos_dir = contents_dir.join("MacOS");
    let resources_dir = contents_dir.join("Resources");
    fs::create_dir_all(&macos_dir)?;
    fs::create_dir_all(&resources_dir)?;

    for (from, name) in [(bin_src, "EODCreationKit"), (root.join("target/release/eod-kit-mcp"), "eod-kit-mcp")] {
        let to = macos_dir.join(name);
        // Remove before copy so APFS allocates a fresh inode/vnode (avoids stale kernel cs_blob SIGKILL).
        let _ = fs::remove_file(&to);
        fs::copy(&from, &to).with_context(|| format!("copying {} -> {}", from.display(), to.display()))?;
    }

    let plist = PLIST.replace("@VERSION@", env!("CARGO_PKG_VERSION"));
    fs::write(contents_dir.join("Info.plist"), plist)?;

    let _ = Command::new("/usr/bin/xattr")
        .args(["-cr"])
        .arg(&app_dir)
        .status();

    let identity = signing_identity();
    if identity.is_none() {
        println!("No signing certificate on this Mac: macOS will ask for folder access again after every build.");
    }
    let sign_status = Command::new("/usr/bin/codesign")
        .args(["--force", "--deep", "--sign", identity.as_deref().unwrap_or("-")])
        .arg(&app_dir)
        .status()
        .context("signing EOD Creation Kit.app")?;
    if !sign_status.success() {
        bail!("codesign failed on {}", app_dir.display());
    }

    println!("Bundled macOS app at: {}", app_dir.display());
    Ok(())
}

/// The developer certificate on this Mac. macOS remembers folder access per signature, and a
/// throwaway one changes with every build, so it would ask the player again each time.
fn signing_identity() -> Option<String> {
    let found = Command::new("/usr/bin/security")
        .args(["find-identity", "-v", "-p", "codesigning"])
        .output()
        .ok()?;
    let list = String::from_utf8_lossy(&found.stdout).into_owned();
    let line = ["Developer ID Application", "Apple Development"]
        .iter()
        .find_map(|kind| list.lines().find(|l| l.contains(kind)))?;
    line.split_whitespace().nth(1).map(str::to_string)
}
