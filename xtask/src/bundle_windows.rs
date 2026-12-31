use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Builds `eod-ffi` (`eod_ffi.dll`) + `eod-kit-mcp` (`eod-kit-mcp.exe`) in release mode and
/// publishes the self-contained Windows x64 WinUI 3 app into `target/windows/EODCreationKit/`.
pub fn run(root: &Path) -> Result<()> {
    println!("Building the editor core DLL and MCP helper (release)...");
    let rust_status = Command::new("cargo")
        .args(["build", "--release", "-p", "eod-ffi", "-p", "eod-kit-mcp"])
        .current_dir(root)
        .status()
        .context("running cargo build --release -p eod-ffi -p eod-kit-mcp")?;
    if !rust_status.success() {
        bail!("cargo build --release -p eod-ffi -p eod-kit-mcp failed");
    }

    let dll_name = if cfg!(windows) { "eod_ffi.dll" } else { "libeod_ffi.dylib" };
    let mcp_name = if cfg!(windows) { "eod-kit-mcp.exe" } else { "eod-kit-mcp" };
    let dll_src = root.join("target/release").join(dll_name);
    let mcp_src = root.join("target/release").join(mcp_name);
    if !dll_src.is_file() {
        bail!("expected built FFI library at {}", dll_src.display());
    }
    if !mcp_src.is_file() {
        bail!("expected built MCP helper at {}", mcp_src.display());
    }

    let csproj = root.join("apps/windows-winui3/EODCreationKit/EODCreationKit.csproj");
    let out_dir = root.join("target/windows/EODCreationKit");
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir)
            .with_context(|| format!("clearing {}", out_dir.display()))?;
    }
    fs::create_dir_all(&out_dir)?;

    println!("Publishing self-contained WinUI 3 Windows x64 app (Release)...");
    let dotnet_status = Command::new("dotnet")
        .args([
            "publish",
            &csproj.to_string_lossy(),
            "-c",
            "Release",
            "-r",
            "win-x64",
            "-p:Platform=x64",
            "--self-contained",
            "true",
            "-o",
            &out_dir.to_string_lossy(),
        ])
        .current_dir(root)
        .status()
        .context("running dotnet publish for EODCreationKit.csproj")?;
    if !dotnet_status.success() {
        bail!("dotnet publish failed for {}", csproj.display());
    }

    for (src, dst_name) in [(&dll_src, dll_name), (&mcp_src, mcp_name)] {
        let dst = out_dir.join(dst_name);
        fs::copy(src, &dst)
            .with_context(|| format!("copying {} -> {}", src.display(), dst.display()))?;
    }

    println!("Bundled Windows WinUI 3 x64 app at: {}", out_dir.display());
    Ok(())
}
