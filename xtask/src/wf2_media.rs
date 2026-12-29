use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Extracts scene-change + 2-second interval keyframes and stitches a contact sheet via `ffmpeg`.
pub fn extract_video_frames(video_path: &Path, frames_dir: &Path) -> Result<usize> {
    fs::create_dir_all(frames_dir)
        .with_context(|| format!("creating {}", frames_dir.display()))?;

    // Clear stale frames before extracting.
    for entry in fs::read_dir(frames_dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }

    let frame_pattern = frames_dir.join("frame_%03d.png");
    let vf_expr =
        "select='gt(scene,0.3)+isnan(prev_selected_t)+gte(t-prev_selected_t,2)',scale=640:-2";

    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-i",
        ])
        .arg(video_path)
        .args(["-vf", vf_expr, "-fps_mode", "vfr"])
        .arg(&frame_pattern)
        .status()
        .context("invoking ffmpeg for keyframe extraction")?;

    let mut frame_count = count_frames(frames_dir)?;
    if !status.success() || frame_count == 0 {
        // Fallback for very short clips or single-frame GIFs: extract first frame.
        let fallback = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(video_path)
            .args(["-vf", "scale=640:-2", "-vframes", "1"])
            .arg(frames_dir.join("frame_001.png"))
            .status()
            .context("invoking ffmpeg fallback frame extraction")?;
        if !fallback.success() {
            bail!(
                "ffmpeg failed to extract frames from {}",
                video_path.display()
            );
        }
        frame_count = count_frames(frames_dir)?;
    }

    if frame_count == 0 {
        bail!("no frames extracted for {}", video_path.display());
    }

    let cols = frame_count.clamp(1, 4);
    let rows = (frame_count + cols - 1) / cols;
    let tile_filter = format!("scale=480:-2,tile={cols}x{rows}:padding=4:margin=4:color=0x1e1e1e");
    let contact_sheet = frames_dir.join("contact_sheet.png");

    let tile_status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&frame_pattern)
        .args(["-frames:v", "1", "-vf", &tile_filter])
        .arg(&contact_sheet)
        .status()
        .context("invoking ffmpeg for contact sheet stitching")?;

    if !tile_status.success() || !contact_sheet.exists() {
        bail!(
            "ffmpeg failed to generate contact sheet for {}",
            video_path.display()
        );
    }

    Ok(frame_count)
}

fn count_frames(frames_dir: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(frames_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("frame_") && name.ends_with(".png") {
            count += 1;
        }
    }
    Ok(count)
}
