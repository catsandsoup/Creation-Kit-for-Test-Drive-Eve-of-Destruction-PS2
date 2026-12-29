//! Fast Rust-side search, filtering, and category classification for `UniversalCatalog`.

use crate::retail_index::UniversalCatalog;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetTab {
    Objects,
    Materials,
    Textures,
    Decals,
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetQuery {
    pub tab: Option<AssetTab>,
    pub search: Option<String>,
    pub category: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetSearchItem {
    pub tab: AssetTab,
    pub key: String,
    pub name: String,
    pub category: String,
    pub archive_rel: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetSearchResult {
    pub tab: AssetTab,
    pub total_in_tab: usize,
    pub matched_count: usize,
    pub items: Vec<AssetSearchItem>,
}

/// Filters and searches `UniversalCatalog` in Rust for virtualized SwiftUI/WinUI grids.
pub fn query_catalog(catalog: &UniversalCatalog, query: &AssetQuery) -> AssetSearchResult {
    let tab = query.tab.unwrap_or(AssetTab::Objects);
    let needle = query
        .search
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let cat_filter = query
        .category
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut all_items = Vec::new();
    let total_in_tab = match tab {
        AssetTab::Objects => {
            for o in &catalog.objects {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Objects,
                    key: o.key.clone(),
                    name: o.name.clone(),
                    category: o.category.clone(),
                    archive_rel: o.archive_rel.clone(),
                    detail: format!("{} tris · {}", o.tri_count, o.archive_kind),
                });
            }
            catalog.objects.len()
        }
        AssetTab::Materials => {
            for m in &catalog.materials {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Materials,
                    key: m.key.clone(),
                    name: m.name.clone(),
                    category: m.surface_hint.clone(),
                    archive_rel: m.texture_key.clone(),
                    detail: format!("{} · {}", m.alpha_kind, m.surface_hint),
                });
            }
            catalog.materials.len()
        }
        AssetTab::Textures => {
            for t in &catalog.textures {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Textures,
                    key: t.key.clone(),
                    name: t.name.clone(),
                    category: t.alpha_kind.clone(),
                    archive_rel: t.archive_rel.clone(),
                    detail: format!("{}x{} · {}bpp", t.width, t.height, t.bits_per_pixel),
                });
            }
            catalog.textures.len()
        }
        AssetTab::Decals => {
            let decals: Vec<_> = catalog.textures.iter().filter(|t| t.is_decal).collect();
            for t in &decals {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Decals,
                    key: t.key.clone(),
                    name: t.name.clone(),
                    category: "Decals".to_string(),
                    archive_rel: t.archive_rel.clone(),
                    detail: format!("{}x{} · {}", t.width, t.height, t.alpha_kind),
                });
            }
            decals.len()
        }
        AssetTab::All => {
            for o in &catalog.objects {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Objects,
                    key: o.key.clone(),
                    name: o.name.clone(),
                    category: o.category.clone(),
                    archive_rel: o.archive_rel.clone(),
                    detail: format!("{} tris", o.tri_count),
                });
            }
            for t in &catalog.textures {
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Textures,
                    key: t.key.clone(),
                    name: t.name.clone(),
                    category: t.alpha_kind.clone(),
                    archive_rel: t.archive_rel.clone(),
                    detail: format!("{}x{}", t.width, t.height),
                });
            }
            catalog.objects.len() + catalog.textures.len()
        }
    };

    let filtered: Vec<AssetSearchItem> = all_items
        .into_iter()
        .filter(|item| {
            if let Some(ref cat) = cat_filter {
                if !item.category.to_ascii_lowercase().contains(cat) {
                    return false;
                }
            }
            if let Some(ref q) = needle {
                let hay = format!(
                    "{} {} {} {}",
                    item.name, item.category, item.archive_rel, item.key
                )
                .to_ascii_lowercase();
                hay.contains(q)
            } else {
                true
            }
        })
        .collect();

    let matched_count = filtered.len();
    let items = match query.limit {
        Some(lim) => filtered.into_iter().take(lim).collect(),
        None => filtered,
    };

    AssetSearchResult {
        tab,
        total_in_tab,
        matched_count,
        items,
    }
}

pub(crate) fn friendly_name(raw: &str, textures: &[String], stem: &str, kind: &str) -> String {
    let mut base = raw.split('.').next().unwrap_or(raw).to_string();
    if base.eq_ignore_ascii_case("track") || base.eq_ignore_ascii_case("car") || base.is_empty() {
        if let Some(t) = textures.iter().find(|t| {
            !t.is_empty() && !t.eq_ignore_ascii_case("shadow") && !t.eq_ignore_ascii_case("white")
        }) {
            base = t.clone();
        }
    }
    if base.is_empty() {
        base = stem.to_string();
    }
    if kind == "CAR" {
        format!("{stem} ({base})")
    } else {
        format!("{base} [{stem}]")
    }
}

pub(crate) fn classify_asset_category(kind: &str, name: &str, textures: &[String]) -> String {
    if kind == "CAR" {
        return "Vehicles & Wrecks".to_string();
    }
    let mut combined = name.to_ascii_lowercase();
    for t in textures {
        combined.push(' ');
        combined.push_str(&t.to_ascii_lowercase());
    }
    let has = |words: &[&str]| words.iter().any(|w| combined.contains(w));
    if has(&["sky", "cloud", "horizon", "sun", "star"]) {
        "Skies & Environments"
    } else if has(&["tree", "bush", "pine", "oak", "palm", "foliage", "leaf", "shrub", "fern", "grass"]) {
        "Foliage"
    } else if has(&["ramp", "jump", "bridge", "stunt", "bump"]) {
        "Ramps & Stunts"
    } else if has(&["wall", "fence", "guard", "rail", "barrier", "tire", "hay", "bale", "cone", "jersey", "post"]) {
        "Barriers & Walls"
    } else if has(&["sign", "banner", "flag", "billboard", "poster", "board", "logo", "arch"]) {
        "Signs & Banners"
    } else if has(&["barn", "house", "stand", "bleacher", "tower", "shed", "silo", "tent", "building", "booth", "roof", "garage"]) {
        "Structures & Stands"
    } else {
        "Track Props"
    }
    .to_string()
}

pub(crate) fn is_decal_texture(name_lower: &str, alpha_kind: &str) -> bool {
    let words = [
        "skid", "decal", "mark", "stain", "crack", "oil", "mud", "stripe", "line", "logo", "sign",
        "arrow", "number",
    ];
    words.iter().any(|w| name_lower.contains(w))
        || (alpha_kind == "blend" && !name_lower.contains("sky"))
}

pub(crate) fn infer_surface_hint(name_lower: &str) -> &'static str {
    if name_lower.contains("asph") || name_lower.contains("tarmac") || name_lower.contains("road") {
        "Asphalt"
    } else if name_lower.contains("mud") {
        "Mud"
    } else if name_lower.contains("dirt") || name_lower.contains("gravel") {
        "Dirt"
    } else if name_lower.contains("grass") || name_lower.contains("turf") {
        "Grass"
    } else if name_lower.contains("sand") {
        "Sand"
    } else if name_lower.contains("rock") || name_lower.contains("stone") {
        "Rock"
    } else if name_lower.contains("metal") || name_lower.contains("rust") || name_lower.contains("car") {
        "Metal"
    } else {
        "Generic"
    }
}

pub(crate) fn retail_track_display_name(stem: &str) -> String {
    match stem {
        "HOMEBASE" => "Home Base".to_string(),
        "SPRING_1" => "Spring Valley".to_string(),
        "EMPTYT_1" => "Empty Track".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_ascii_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => "Unknown Track".to_string(),
            }
        }
    }
}
