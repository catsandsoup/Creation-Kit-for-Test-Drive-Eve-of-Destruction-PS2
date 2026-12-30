//! Fast Rust-side search, filtering, and category classification for `UniversalCatalog`.

use crate::retail_index::{CatalogTextureEntry, UniversalCatalog};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetTab {
    Objects,
    Materials,
    Textures,
    Decals,
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_archive_rel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_member: Option<String>,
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

    // Build fast lookup tables so Objects, Materials, Textures, and Decals all carry real thumbnails.
    let mut tex_by_key: HashMap<&str, &CatalogTextureEntry> =
        HashMap::with_capacity(catalog.textures.len());
    let mut tex_by_name: HashMap<String, &CatalogTextureEntry> =
        HashMap::with_capacity(catalog.textures.len());
    let mut tex_by_arc_and_name: HashMap<(String, String), &CatalogTextureEntry> =
        HashMap::with_capacity(catalog.textures.len());
    for t in &catalog.textures {
        tex_by_key.insert(t.key.as_str(), t);
        let m_low = t.member.to_ascii_lowercase();
        let n_low = t.name.to_ascii_lowercase();
        tex_by_arc_and_name.insert((t.archive_rel.clone(), m_low.clone()), t);
        tex_by_arc_and_name.insert((t.archive_rel.clone(), n_low.clone()), t);
        tex_by_name.entry(m_low).or_insert(t);
        tex_by_name.entry(n_low).or_insert(t);
    }

    let resolve_object_thumb = |archive_rel: &str, textures: &[String]| -> (Option<String>, Option<String>) {
        for raw in textures {
            let low = raw.to_ascii_lowercase();
            if low.is_empty() || low == "shadow" || low == "white" {
                continue;
            }
            let stem = low.trim_end_matches(".tex").to_string();
            if let Some(t) = tex_by_arc_and_name
                .get(&(archive_rel.to_string(), low.clone()))
                .or_else(|| tex_by_arc_and_name.get(&(archive_rel.to_string(), stem.clone())))
                .or_else(|| tex_by_name.get(&low))
                .or_else(|| tex_by_name.get(&stem))
            {
                return (Some(t.archive_rel.clone()), Some(t.member.clone()));
            }
        }
        (None, None)
    };

    let mut all_items = Vec::new();
    let total_in_tab = match tab {
        AssetTab::Objects => {
            for o in &catalog.objects {
                let (ta, tm) = resolve_object_thumb(&o.archive_rel, &o.textures);
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Objects,
                    key: o.key.clone(),
                    name: o.name.clone(),
                    category: o.category.clone(),
                    archive_rel: o.archive_rel.clone(),
                    detail: format!("{} tris · {}", o.tri_count, o.archive_kind),
                    thumb_archive_rel: ta,
                    thumb_member: tm,
                });
            }
            catalog.objects.len()
        }
        AssetTab::Materials => {
            for m in &catalog.materials {
                let (ta, tm) = tex_by_key
                    .get(m.texture_key.as_str())
                    .map(|t| (Some(t.archive_rel.clone()), Some(t.member.clone())))
                    .unwrap_or((None, None));
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Materials,
                    key: m.key.clone(),
                    name: m.name.clone(),
                    category: m.surface_hint.clone(),
                    archive_rel: m.texture_key.clone(),
                    detail: format!("{} · {}", m.alpha_kind, m.surface_hint),
                    thumb_archive_rel: ta,
                    thumb_member: tm,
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
                    thumb_archive_rel: Some(t.archive_rel.clone()),
                    thumb_member: Some(t.member.clone()),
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
                    thumb_archive_rel: Some(t.archive_rel.clone()),
                    thumb_member: Some(t.member.clone()),
                });
            }
            decals.len()
        }
        AssetTab::All => {
            for o in &catalog.objects {
                let (ta, tm) = resolve_object_thumb(&o.archive_rel, &o.textures);
                all_items.push(AssetSearchItem {
                    tab: AssetTab::Objects,
                    key: o.key.clone(),
                    name: o.name.clone(),
                    category: o.category.clone(),
                    archive_rel: o.archive_rel.clone(),
                    detail: format!("{} tris", o.tri_count),
                    thumb_archive_rel: ta,
                    thumb_member: tm,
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
                    thumb_archive_rel: Some(t.archive_rel.clone()),
                    thumb_member: Some(t.member.clone()),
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
    let base = match base.trim_end_matches(".tex") {
        "" => stem.to_string(),
        b => b.to_string(),
    };
    if kind == "CAR" {
        format!("{stem} ({base})")
    } else {
        format!("{base} · {}", retail_track_display_name(stem))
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
        // Three towns go by another name on the game's own screens.
        "SPRING_1" => "Ashland (Spring)".to_string(),
        "AFTON" => "Woodly (Afton)".to_string(),
        "BEMIDJI" => "Hampton (Bemidji)".to_string(),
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
