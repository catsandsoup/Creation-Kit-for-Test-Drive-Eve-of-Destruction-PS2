//! The tools that look instead of edit, and the words the chat uses for every tool.

use crate::agent_desk::{AgentDesk, ToolAnswer, MOST_EDITS_AT_ONCE};
use crate::canvas_math::{camera, framed};
use crate::live_ground::steepness;
use crate::live_link::SimMode;
use crate::photo::next_photo;
use crate::world_query::{entity_bounds, game_view};
use eod_cooker::run_track_check;
use eod_core::{base_of, command_tools, execute_query, picture_query, PathRef, StudioQuery, StudioQueryResponse, ToolInfo};
use eod_formats::{png_bytes, AssetQuery, AssetTab, EntityLayer};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

const PICTURE_SIZE: u32 = 1024;
/// Until a moved camera is where it was sent.
const CAMERA_MOVE: Duration = Duration::from_millis(150);

/// What every assistant is told before it starts.
pub const GUIDE: &str = "You edit a race track for the game Test Drive: Eve of Destruction inside EOD Creation Kit, together with a person who watches the running game. \
Positions are metres [x, y, z]; y is up. Everything you change shows at once in the running game and can be undone.\n\
Start with track_status. Find things to place with find_assets, and check unknown ones with asset_picture. Ask ground_height before placing things, and put many objects with batch_spawn_entities or edit_many so they are one step to undo. \
Check your work with look, and with check_track after changing a race route. If something is refused or looks wrong, fix it or say so plainly; never claim more than you saw.\n\
Only delete, save or export when the person asks for it. Answer in short, plain language without tool names, ids or file paths.\n\
To bring in a map from another game: work out the file format, convert the geometry into .obj files with .mtl and .png or .tga pictures (y up, metres, one file for each part of the map, at its place in the map), and bring each in with import_custom_model without a position. Take the racing line from the map's own computer-driver data if it has any and set it with set_nav_main_route, then add checkpoints and run check_track. Only convert files the person gave you.";

pub(crate) fn all_tools() -> Vec<ToolInfo> {
    let mut tools = vec![
        tool("track_status", "The open project and track, whether the game is running, and every line, road and race route.", json!({}), &[]),
        tool("find_objects", "Objects on the track, nearest first when near is given: id, name, position, layer.", json!({
            "text": {"type": "string", "description": "Part of the name"},
            "near": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
            "radius_m": {"type": "number"},
            "placed_only": {"type": "boolean", "description": "Leave out what the original track came with"},
            "layer": {"type": "string", "enum": ["permanent", "chaos"]},
            "limit": {"type": "integer", "maximum": 200}
        }), &[]),
        tool("find_assets", "Searches the library of everything in the game. Gives the key other tools need.", json!({
            "search": {"type": "string", "description": "One word works best, such as tire, barrier, stand or sign"},
            "tab": {"type": "string", "enum": ["objects", "materials", "textures", "decals"]},
            "category": {"type": "string"},
            "limit": {"type": "integer", "maximum": 100}
        }), &[]),
        tool("asset_picture", "A picture of a library object.", json!({"asset_key": {"type": "string"}}), &["asset_key"]),
        tool("ground_height", "How high and how steep the ground is at points [x, z] of the running track.", json!({
            "points": {"type": "array", "maxItems": 500, "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}},
            "below_y": {"type": "number", "description": "Only ground under this height, for the road below a bridge"}
        }), &["points"]),
        tool("object_size", "The box an object takes up on the running track.", json!({"entity_id": {"type": "integer"}}), &["entity_id"]),
        tool("line_points", "The points of a line, road, marking or race route.", json!({"path": {"type": "object", "description": "As track_status lists it"}}), &["path"]),
        tool("look", "A picture from the running game: what the person sees, or from a place you choose. The person's own view stays where it is.", json!({
            "from": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Where to stand"},
            "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "What to look at"},
            "entity_id": {"type": "integer", "description": "Show this object instead"}
        }), &[]),
        tool("check_track", "Looks for problems in the race route.", json!({}), &[]),
        tool("edit_many", "Runs several editing tools as one step to undo. If one of them fails, none is made. Ground is measured once, before the first edit.", json!({
            "edits": {"type": "array", "maxItems": MOST_EDITS_AT_ONCE, "items": {
                "type": "object", "required": ["tool", "arguments"],
                "properties": {"tool": {"type": "string"}, "arguments": {"type": "object"}}
            }}
        }), &["edits"]),
    ];
    tools.extend(command_tools());
    tools
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> ToolInfo {
    ToolInfo {
        name: name.into(),
        description: description.into(),
        input_schema: json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindObjects {
    text: Option<String>,
    near: Option<[f32; 3]>,
    radius_m: Option<f32>,
    #[serde(default)]
    placed_only: bool,
    layer: Option<EntityLayer>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindAssets {
    search: Option<String>,
    tab: Option<AssetTab>,
    category: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    from: Option<[f32; 3]>,
    at: Option<[f32; 3]>,
    entity_id: Option<u64>,
}

fn read<T: DeserializeOwned>(arguments: &Value) -> Result<T, String> {
    let fields = if arguments.is_null() { json!({}) } else { arguments.clone() };
    serde_json::from_value(fields).map_err(|e| e.to_string())
}

fn field<T: DeserializeOwned>(arguments: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(arguments[name].clone()).map_err(|e| format!("{name}: {e}"))
}

/// `None` when this is not a tool that looks.
pub(crate) fn read_tool(desk: &AgentDesk, name: &str, arguments: &Value) -> Option<Result<ToolAnswer, String>> {
    Some(match name {
        "track_status" => status(desk),
        "find_objects" => read(arguments).and_then(|q| find_objects(desk, q)),
        "find_assets" => read(arguments).and_then(|q| find_assets(desk, q)),
        "asset_picture" => field(arguments, "asset_key").and_then(|key| asset_picture(desk, key)),
        "ground_height" => ground(desk, arguments),
        "object_size" => field(arguments, "entity_id")
            .and_then(|id| entity_bounds(&desk.link, id))
            .map(|(min, max)| ToolAnswer::json(&json!({"min": min, "max": max}))),
        "line_points" => field::<PathRef>(arguments, "path").and_then(|path| {
            let (points, closed) = desk.studio()?.path_points(path).ok_or("There is no such line")?;
            Ok(ToolAnswer::json(&json!({"points": points, "closed": closed})))
        }),
        "look" => read(arguments).and_then(|q| look(desk, q)),
        "check_track" => desk.studio().map(|s| {
            let issues = run_track_check(s.navigation());
            ToolAnswer::json(&if issues.is_empty() { json!({"problems": "none"}) } else { json!({"problems": issues}) })
        }),
        _ => return None,
    })
}

fn status(desk: &AgentDesk) -> Result<ToolAnswer, String> {
    let game = desk.supervisor.lock().map_err(|_| "supervisor lock poisoned")?.poll_status();
    let studio = desk.studio()?;
    let project = studio.project().ok_or("No track is open. Ask the person to open or create one.")?;
    let entities = studio.scene().map(|s| s.entities.as_slice()).unwrap_or_default();
    let placed = entities.iter().filter(|e| e.retail_object.is_none()).count();
    Ok(ToolAnswer::json(&json!({
        "project": project.settings.name,
        "track": studio.scene().map(|s| &s.track_id),
        "made_from": studio.active_environment(),
        "unsaved_changes": studio.is_dirty(),
        "objects_placed": placed,
        "objects_of_the_original_track": entities.len() - placed,
        "plants": studio.foliage().instances.len(),
        "ground": studio.terrain().map(eod_core::TerrainSummary::from_delta),
        "lines": studio.path_list(),
        "race": studio.nav_info(),
        "game": {"running": game.connected, "view": game.sim_mode, "camera": game.camera_pos, "crashed": game.crashed},
    })))
}

fn find_objects(desk: &AgentDesk, q: FindObjects) -> Result<ToolAnswer, String> {
    let studio = desk.studio()?;
    let scene = studio.scene().ok_or("No track is open")?;
    let text = q.text.unwrap_or_default().to_lowercase();
    let base = |e: &eod_formats::SceneEntity| base_of(&e.transform, e.asset_key.as_deref());
    let far = |p: [f32; 3]| q.near.map_or(0.0, |n| (0..3).map(|k| (p[k] - n[k]).powi(2)).sum::<f32>().sqrt());
    let mut found: Vec<_> = scene
        .entities
        .iter()
        .filter(|e| e.name.to_lowercase().contains(&text) && q.layer.is_none_or(|l| l == e.layer))
        .filter(|e| !(q.placed_only && e.retail_object.is_some()))
        .map(|e| (far(base(e)), e))
        .filter(|(d, _)| q.radius_m.is_none_or(|r| *d <= r))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let rows = found.iter().take(q.limit.unwrap_or(50).min(200)).map(|(d, e)| {
        let mut row = json!({
            "id": e.id, "name": e.name, "position": base(e), "layer": e.layer,
            "asset_key": e.asset_key, "original": e.retail_object.is_some(),
        });
        if q.near.is_some() {
            row["distance_m"] = json!(d);
        }
        if !e.visible {
            row["hidden"] = json!(true);
        }
        row
    });
    let rows: Vec<Value> = rows.collect();
    Ok(ToolAnswer::json(&json!({"found": found.len(), "objects": rows})))
}

fn search(desk: &AgentDesk, asset_query: AssetQuery) -> Result<eod_formats::AssetSearchResult, String> {
    match execute_query(&*desk.studio()?, StudioQuery::QueryAssets { cache_dir: None, asset_query })? {
        StudioQueryResponse::Assets { result } => Ok(result),
        _ => Err("the library did not answer".into()),
    }
}

fn find_assets(desk: &AgentDesk, q: FindAssets) -> Result<ToolAnswer, String> {
    let limit = Some(q.limit.unwrap_or(30).min(100));
    let found = search(desk, AssetQuery { tab: q.tab, search: q.search, category: q.category, limit })?;
    let rows = found.items.iter().map(|i| json!({"key": i.key, "name": i.name, "category": i.category, "from": i.archive_rel, "detail": i.detail}));
    Ok(ToolAnswer::json(&json!({"found": found.matched_count, "assets": rows.collect::<Vec<_>>()})))
}

fn asset_picture(desk: &AgentDesk, key: String) -> Result<ToolAnswer, String> {
    let found = search(desk, AssetQuery { search: Some(key.clone()), limit: Some(50), ..AssetQuery::default() })?;
    let item = found.items.into_iter().find(|i| i.key == key).ok_or("There is no such object in the library")?;
    let query = StudioQuery::ObjectThumbnail { disc_dir: None, cache_dir: None, archive_rel: item.archive_rel, key };
    let Some(StudioQueryResponse::Thumbnail { png_path }) = picture_query(&query).transpose()? else {
        return Err("This object has no picture".into());
    };
    let png = std::fs::read(png_path).map_err(|e| e.to_string())?;
    Ok(ToolAnswer { png: Some(png), ..ToolAnswer::text(format!("{} ({})", item.name, item.detail)) })
}

fn ground(desk: &AgentDesk, arguments: &Value) -> Result<ToolAnswer, String> {
    const ABOVE_EVERYTHING: f32 = 5000.0;
    let points: Vec<[f32; 2]> = field(arguments, "points")?;
    if points.is_empty() || points.len() > 500 || points.iter().flatten().any(|v| !v.is_finite()) {
        return Err("points must be 1 to 500 pairs [x, z]".into());
    }
    let below = arguments["below_y"].as_f64().map_or(ABOVE_EVERYTHING, |y| y as f32);
    let rows = steepness(&desk.link, &points, below)?;
    let rows: Vec<_> = points.iter().zip(rows).map(|(p, g)| match g {
        Some([y, slope]) => json!({"position": [p[0], y, p[1]], "slope_deg": slope.round()}),
        None => json!({"position": [p[0], null, p[1]], "note": "no ground here"}),
    }).collect();
    Ok(ToolAnswer::json(&json!(rows)))
}

fn look(desk: &AgentDesk, q: Look) -> Result<ToolAnswer, String> {
    let now = camera(&game_view(&desk.link)?).ok_or("the game shows no picture yet")?;
    let mut there = now;
    if let Some(id) = q.entity_id {
        let (min, max) = entity_bounds(&desk.link, id)?;
        there = framed(now, min, max);
    } else if q.from.is_some() || q.at.is_some() {
        let at = q.at.ok_or("look needs a place to look at")?;
        let from = q.from.unwrap_or([at[0] - 25.0, at[1] + 18.0, at[2] - 25.0]);
        let d = [0, 1, 2].map(|k| at[k] - from[k]);
        if !d.iter().all(|v| v.is_finite()) || d == [0.0; 3] {
            return Err("from and at must be two different places".into());
        }
        (there.pos, there.yaw, there.pitch) = (from, d[0].atan2(d[2]), d[1].atan2(d[0].hypot(d[2])));
    }
    let moved = there != now;
    let point = |c: &crate::canvas::CanvasCamera| -> Result<(), String> {
        desk.supervisor.lock().map_err(|_| "supervisor lock poisoned")?.stream_freecam_pose(c.pos, c.yaw, c.pitch)
    };
    if moved {
        if desk.supervisor.lock().map_err(|_| "supervisor lock poisoned")?.sim_mode == SimMode::Drive {
            return Err("The person is driving, so the camera cannot be moved. Look without a place to see what they see.".into());
        }
        point(&there)?;
        std::thread::sleep(CAMERA_MOVE);
    }
    let photo = next_photo(&desk.pictures);
    if moved {
        point(&now)?;
    }
    let png = png_bytes(&photo?, PICTURE_SIZE).map_err(|e| e.to_string())?;
    let text = json!({"camera": there.pos, "facing": [there.yaw.sin() * there.pitch.cos(), there.pitch.sin(), there.yaw.cos() * there.pitch.cos()]});
    Ok(ToolAnswer { png: Some(png), ..ToolAnswer::json(&text) })
}

/// One line for the chat.
pub(crate) fn describe(name: &str, arguments: &Value, answer: &ToolAnswer) -> String {
    let word = |field: &str| arguments[field].as_str().unwrap_or_default().trim().to_string();
    let said: Value = serde_json::from_str(&answer.text).unwrap_or(Value::Null);
    if answer.failed {
        let why = said["problem"].as_str().unwrap_or(&answer.text);
        return format!("Did not work: {why}");
    }
    match name {
        "track_status" => "Read the track".into(),
        "find_objects" => format!("Found {} objects on the track", said["found"]),
        "find_assets" if word("search").is_empty() => "Looked through the library".into(),
        "find_assets" => format!("Searched the library for “{}”", word("search")),
        "asset_picture" => format!("Looked at {}", answer.text),
        "ground_height" => "Measured the ground".into(),
        "object_size" => "Measured an object".into(),
        "line_points" => "Read a line".into(),
        "look" => "Looked at the running game".into(),
        "check_track" => "Checked the race route".into(),
        _ => {
            let done: Vec<&str> = said["done"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            match done.as_slice() {
                [] => name.replace('_', " "),
                [one] => (*one).to_string(),
                [first, ..] => format!("{first}, and more in one step"),
            }
        }
    }
}
