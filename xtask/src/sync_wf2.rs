use crate::wf2_markdown::render_page_markdown;
use crate::wf2_media;
use anyhow::{Context, Result};
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;
use std::time::Duration;
use url::Url;

const WF2_BASE_URL: &str = "https://modding.wreckfestgame.com/";

#[derive(Debug, Serialize)]
struct Manifest {
    source_url: String,
    pages: BTreeMap<String, String>,
    images: BTreeMap<String, String>,
    videos: BTreeMap<String, String>,
    video_frames: BTreeMap<String, VideoFrameEntry>,
}

#[derive(Debug, Serialize)]
struct VideoFrameEntry {
    frame_count: usize,
    contact_sheet_sha256: String,
}

pub fn run(root: &Path) -> Result<()> {
    let wf2_root = root.join("reference/wf2_modding");
    let pages_dir = wf2_root.join("pages");
    let images_dir = wf2_root.join("media/images");
    let videos_dir = wf2_root.join("media/videos");
    let frames_root = wf2_root.join("media/video_frames");

    fs::create_dir_all(&pages_dir)?;
    fs::create_dir_all(&images_dir)?;
    fs::create_dir_all(&videos_dir)?;
    fs::create_dir_all(&frames_root)?;

    let client = Client::builder()
        .user_agent("eod-creation-kit-xtask/0.1")
        .timeout(Duration::from_secs(30))
        .build()?;

    let base = Url::parse(WF2_BASE_URL)?;
    let mut queue = VecDeque::new();
    let mut visited_pages: HashSet<String> = HashSet::new();
    let mut downloaded_images: BTreeMap<String, String> = BTreeMap::new();
    let mut downloaded_videos: BTreeMap<String, String> = BTreeMap::new();
    let mut saved_pages: BTreeMap<String, String> = BTreeMap::new();

    queue.push_back(base.clone());
    visited_pages.insert(normalize_page_url(&base));

    let a_sel = Selector::parse("a[href]").unwrap();
    let img_sel = Selector::parse("img[src]").unwrap();
    let video_sel = Selector::parse("video[src], video source[src]").unwrap();

    println!("Syncing WF2 docs from {WF2_BASE_URL} ...");

    while let Some(page_url) = queue.pop_front() {
        let resp = match client.get(page_url.clone()).send() {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                eprintln!("  [warn] HTTP {} for {}", r.status(), page_url);
                continue;
            }
            Err(err) => {
                eprintln!("  [warn] fetch error for {page_url}: {err}");
                continue;
            }
        };

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !content_type.contains("text/html") && !page_url.path().ends_with(".html") && page_url.path() != "/" {
            continue;
        }

        let html_text = resp.text()?;
        let doc = Html::parse_document(&html_text);

        // Discover same-origin HTML links & direct media links.
        for el in doc.select(&a_sel) {
            let Some(href) = el.value().attr("href") else { continue };
            let Ok(mut target) = page_url.join(href) else { continue };
            target.set_fragment(None);
            target.set_query(None);
            if target.host_str() != base.host_str() {
                continue;
            }
            let path_lower = target.path().to_ascii_lowercase();
            if is_video_ext(&path_lower) {
                download_media(&client, &target, &videos_dir, &mut downloaded_videos)?;
            } else if is_image_ext(&path_lower) {
                download_media(&client, &target, &images_dir, &mut downloaded_images)?;
            } else if path_lower.ends_with(".html") || path_lower.ends_with('/') {
                let norm = normalize_page_url(&target);
                if visited_pages.insert(norm) {
                    queue.push_back(target);
                }
            }
        }

        // Download images (treat .gif as video so keyframes + contact sheets are generated too).
        for el in doc.select(&img_sel) {
            let Some(src) = el.value().attr("src") else { continue };
            let Ok(mut target) = page_url.join(src) else { continue };
            target.set_fragment(None);
            if target.host_str() != base.host_str() {
                continue;
            }
            let path_lower = target.path().to_ascii_lowercase();
            if is_video_ext(&path_lower) {
                download_media(&client, &target, &videos_dir, &mut downloaded_videos)?;
            } else {
                download_media(&client, &target, &images_dir, &mut downloaded_images)?;
            }
        }

        // Download videos.
        for el in doc.select(&video_sel) {
            let Some(src) = el.value().attr("src") else { continue };
            let Ok(mut target) = page_url.join(src) else { continue };
            target.set_fragment(None);
            if target.host_str() != base.host_str() {
                continue;
            }
            download_media(&client, &target, &videos_dir, &mut downloaded_videos)?;
        }

        // Render clean Markdown with local media links.
        let slug = page_slug(&page_url);
        let md = render_page_markdown(&page_url, &doc);
        let md_path = pages_dir.join(format!("{slug}.md"));
        fs::write(&md_path, &md)?;
        saved_pages.insert(format!("pages/{slug}.md"), sha256_bytes(md.as_bytes()));
    }

    // Extract keyframes & contact sheets for all downloaded videos.
    let mut video_frames: BTreeMap<String, VideoFrameEntry> = BTreeMap::new();
    for rel_video in downloaded_videos.keys() {
        let filename = Path::new(rel_video)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video");
        let stem = Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename);
        let video_path = wf2_root.join(rel_video);
        let out_dir = frames_root.join(stem);
        let count = wf2_media::extract_video_frames(&video_path, &out_dir)?;
        let sheet_bytes = fs::read(out_dir.join("contact_sheet.png"))?;
        video_frames.insert(
            format!("media/video_frames/{stem}"),
            VideoFrameEntry {
                frame_count: count,
                contact_sheet_sha256: sha256_bytes(&sheet_bytes),
            },
        );
    }

    let manifest = Manifest {
        source_url: WF2_BASE_URL.to_string(),
        pages: saved_pages,
        images: downloaded_images,
        videos: downloaded_videos,
        video_frames,
    };

    let manifest_json = serde_json::to_string_pretty(&manifest)?;
    fs::write(wf2_root.join("manifest.json"), manifest_json)?;

    println!(
        "sync-wf2-docs DONE: {} pages, {} images, {} videos ({} frame sets).",
        manifest.pages.len(),
        manifest.images.len(),
        manifest.videos.len(),
        manifest.video_frames.len()
    );
    Ok(())
}

fn download_media(
    client: &Client,
    url: &Url,
    target_dir: &Path,
    registry: &mut BTreeMap<String, String>,
) -> Result<()> {
    let fname = media_filename(url);
    let rel_prefix = if target_dir.ends_with("videos") {
        "media/videos"
    } else {
        "media/images"
    };
    let rel_key = format!("{rel_prefix}/{fname}");
    if registry.contains_key(&rel_key) {
        return Ok(());
    }
    let resp = match client.get(url.clone()).send() {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            eprintln!("  [warn] HTTP {} for media {url}", r.status());
            return Ok(());
        }
        Err(err) => {
            eprintln!("  [warn] media fetch error for {url}: {err}");
            return Ok(());
        }
    };
    let bytes = resp.bytes().with_context(|| format!("reading {url}"))?;
    fs::write(target_dir.join(&fname), &bytes)?;
    registry.insert(rel_key, sha256_bytes(&bytes));
    Ok(())
}

fn normalize_page_url(url: &Url) -> String {
    let path = url.path();
    if path.is_empty() || path == "/" || path == "/index.html" {
        "/index.html".to_string()
    } else {
        path.to_string()
    }
}

pub(crate) fn page_slug(url: &Url) -> String {
    let path = url.path().trim_matches('/');
    if path.is_empty() || path == "index.html" {
        return "index".to_string();
    }
    let stripped = path.strip_suffix(".html").unwrap_or(path);
    stripped.replace('/', "_")
}

pub(crate) fn media_filename(url: &Url) -> String {
    let segs: Vec<&str> = url.path().trim_matches('/').split('/').collect();
    if segs.len() <= 2 {
        segs.last().copied().unwrap_or("asset").to_string()
    } else {
        segs[segs.len() - 2..].join("_")
    }
}

pub(crate) fn is_video_ext(path_lower: &str) -> bool {
    path_lower.ends_with(".mp4")
        || path_lower.ends_with(".webm")
        || path_lower.ends_with(".gif")
        || path_lower.ends_with(".mov")
}

fn is_image_ext(path_lower: &str) -> bool {
    path_lower.ends_with(".png")
        || path_lower.ends_with(".jpg")
        || path_lower.ends_with(".jpeg")
        || path_lower.ends_with(".webp")
        || path_lower.ends_with(".svg")
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
