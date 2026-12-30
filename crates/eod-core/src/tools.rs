//! Every editing command as a tool for AI assistants (`PLAT-AGENT-01`). Names, fields and limits
//! come from `StudioCommand` itself, so a new command cannot be forgotten.

use crate::commands::StudioCommand;
use eod_formats::compose_affine_mat4;
use schemars::schema_for;
use serde::Serialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Commands that stay with the person or the editor: they open or remove whole projects, or are
/// one half of something assistants do in one step.
const NOT_FOR_ASSISTANTS: &[&str] = &[
    "create_project", "open_project", "remove_project_to_trash", "remove_track", "index_retail_assets",
    "query_asset_catalog", "begin_gesture", "end_gesture", "adopt_track_objects", "set_foliage_heights",
];

/// Filled in from the running game.
const FILLED_IN: &[&str] = &["ground", "spacing"];

const ABOUT: &[(&str, &str)] = &[
    ("update_project_settings", "Changes the project's description, author, version or thumbnail."),
    ("add_track", "Adds a track to the project, blank or from a retail track, and opens it."),
    ("save_project", "Saves the project file."),
    ("undo", "Takes back the last change."),
    ("redo", "Makes the last undone change again."),
    ("set_track_edit_mode", "Switches the editor to another editing mode. Not needed for editing with tools."),
    ("spawn_entity", "Places one object. Take asset_key from find_assets. The transform's position is where the middle of its base goes; use ground_height first to stand it on the ground."),
    ("set_entity_transform", "Moves, turns, scales or skews an object that is already there, including the track's own."),
    ("update_entity_meta", "Renames, hides, freezes an object, or moves it between the Permanent and Chaos layers."),
    ("duplicate_entity", "Makes a copy of an object beside it."),
    ("delete_entity", "Deletes an object, including the track's own."),
    ("copy_entity", "Copies an object to the clipboard."),
    ("cut_entity", "Copies an object to the clipboard and deletes it."),
    ("paste_entity", "Places the object from the clipboard."),
    ("clean_chaos", "Deletes every object of the temporary Chaos layer."),
    ("save_current_mode", "Saves the current editing mode's part of the track."),
    ("save_all", "Saves the whole track. Only when the person asks for it."),
    ("set_viewport_tool", "Chooses the person's mouse tool."),
    ("set_gizmo_space", "Handles follow the world or the object."),
    ("toggle_gizmo_space", "Switches the handles between world and object."),
    ("set_snapping", "Sets the steps for moving, turning and scaling with the mouse."),
    ("toggle_snapping", "Turns snapping on or off."),
    ("drop_entity_to_ground", "Stands an object on the ground. Take ground_y from ground_height."),
    ("snap_entity_to_forge_socket", "Joins an object to another one at an offset in the other's own axes."),
    ("add_ruler_point", "Adds a point to the measuring line."),
    ("move_ruler_point", "Moves a point of the measuring line."),
    ("clear_ruler", "Removes the measuring line."),
    ("set_viewport_display", "Chooses how the selection and the camera are shown."),
    ("batch_spawn_entities", "Places many objects at once, as one step to undo. Best for rows, walls and imported scenery."),
    ("paint_terrain_stroke", "Paints a ground layer in a circle."),
    ("fill_terrain_layer", "Covers the whole ground with one layer."),
    ("sculpt_terrain_stroke", "Raises, lowers, smooths, flattens or ramps the ground in a circle. Strength is in metres for raise and lower."),
    ("set_terrain_hole", "Cuts a hole in the ground, or closes one."),
    ("add_terrain_decal", "Draws a marking on the ground, straight or along bend_points."),
    ("update_terrain_decal", "Changes a marking."),
    ("delete_terrain_decal", "Deletes a marking."),
    ("add_decal_group", "Adds a group for markings."),
    ("paint_foliage_stroke", "Plants copies of an object at random in a circle."),
    ("erase_foliage_stroke", "Removes plants in a circle."),
    ("clear_foliage", "Removes all plants."),
    ("start_path", "Starts a line at a point: a spline or road, a marking, or a race route. Add points with edit_path."),
    ("edit_path", "Adds, moves or removes points of a line, closes it, or changes its width."),
    ("delete_path", "Deletes a line."),
    ("toggle_nav_checkpoint", "Makes a point of the main race route a checkpoint, or stops it being one."),
    ("delete_nav_obstacle", "Deletes an obstacle computer drivers avoid."),
    ("set_nav_main_route", "Sets the whole main race route computer drivers follow, in driving order. Points every 10 to 25 m, closer in bends."),
    ("add_nav_alt_route", "Adds an alternative race route."),
    ("add_nav_checkpoints_evenly", "Spreads checkpoints evenly along the main race route."),
    ("set_nav_start_and_pit", "Sets where the race starts, and the pit."),
    ("add_nav_obstacle", "Tells computer drivers to avoid a circle."),
    ("add_generic_spline", "Draws a whole spline or road from its points."),
    ("set_spline_road", "Turns a spline into a road or back."),
    ("fit_ground_to_spline", "Shapes the ground to fit a road."),
    ("place_objects_along_spline", "Places copies of an object along a spline."),
    ("import_custom_model", "Brings an .obj model with its .mtl and pictures into the track. Y is up, 1 unit is 1 metre. Split a map into one file per area or object."),
    ("export_eod_mod_package", "Writes the track as one .eodmod file. Only when the person asks for it."),
];

/// One tool per command an assistant may use.
pub fn command_tools() -> Vec<ToolInfo> {
    let whole = schema_for!(StudioCommand).to_value();
    let defs = whole["$defs"].as_object().cloned().unwrap_or_default();
    let mut tools = Vec::new();
    for variant in whole["oneOf"].as_array().into_iter().flatten() {
        let Some(name) = command_name(variant) else { continue };
        if NOT_FOR_ASSISTANTS.contains(&name) {
            continue;
        }
        let mut schema = variant.clone();
        plain(&mut schema, &defs);
        if let Some(fields) = schema.as_object_mut() {
            fields.remove("description");
            if let Some(p) = fields.get_mut("properties").and_then(Value::as_object_mut) {
                p.remove("cmd");
                p.retain(|field, _| !FILLED_IN.contains(&field.as_str()));
            }
            if let Some(r) = fields.get_mut("required").and_then(Value::as_array_mut) {
                r.retain(|field| field != "cmd");
            }
        }
        let about = ABOUT.iter().find(|(n, _)| *n == name).map_or("", |(_, about)| about);
        tools.push(ToolInfo { name: name.into(), description: about.into(), input_schema: schema });
    }
    tools
}

/// The command behind a tool call.
pub fn command_from_tool(name: &str, arguments: &Value) -> Result<StudioCommand, String> {
    if NOT_FOR_ASSISTANTS.contains(&name) {
        return Err(format!("{name} is for the person at the editor"));
    }
    let mut fields = match arguments {
        Value::Object(fields) => fields.clone(),
        Value::Null => Map::new(),
        _ => return Err("the arguments must be an object".into()),
    };
    fields.insert("cmd".into(), json!(name));
    let mut command = Value::Object(fields);
    place(&mut command)?;
    serde_json::from_value(command).map_err(|e| e.to_string())
}

fn command_name(variant: &Value) -> Option<&str> {
    variant["properties"]["cmd"]["const"].as_str()
}

/// Puts shared types where they are used, and drops notes meant for programmers.
fn plain(schema: &mut Value, defs: &Map<String, Value>) {
    if let Some(name) = schema["$ref"].as_str().and_then(|r| r.strip_prefix("#/$defs/")) {
        *schema = defs.get(name).cloned().unwrap_or_else(|| json!({}));
    }
    match schema {
        Value::Object(fields) => {
            if let Some(text) = fields.get("description").and_then(Value::as_str) {
                let kept: Vec<&str> = text.lines().filter(|l| !l.contains("ledger:")).collect();
                let kept = kept.join(" ").trim().to_string();
                fields.insert("description".into(), json!(kept));
            }
            for (name, inner) in fields.iter_mut() {
                if name == "transform" {
                    *inner = placement();
                } else {
                    plain(inner, defs);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|i| plain(i, defs)),
        _ => {}
    }
}

fn placement() -> Value {
    let three = |about: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": about});
    json!({
        "type": "object",
        "required": ["position"],
        "additionalProperties": false,
        "properties": {
            "position": three("Metres: x, y (up), z."),
            "rotation_deg": three("Around x, y and z. y turns it on the spot."),
            "scale": three("1 is the original size."),
            "skew": three("Slant xy, xz, yz. 0 is none."),
        }
    })
}

/// Turns every `{position, rotation_deg, scale, skew}` into the matrix the editor works with.
fn place(value: &mut Value) -> Result<(), String> {
    match value {
        Value::Object(fields) => {
            for (name, inner) in fields.iter_mut() {
                if name == "transform" && inner.is_object() {
                    *inner = json!(matrix(inner)?);
                } else {
                    place(inner)?;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                place(item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn matrix(placement: &Value) -> Result<[f32; 16], String> {
    let three = |name: &str, without: Option<[f32; 3]>| match placement.get(name) {
        None => without.ok_or(format!("transform needs a {name}")),
        Some(v) => serde_json::from_value::<[f32; 3]>(v.clone()).map_err(|_| format!("{name} must be three numbers")),
    };
    Ok(compose_affine_mat4(
        three("position", None)?,
        three("rotation_deg", Some([0.0; 3]))?,
        three("scale", Some([1.0; 3]))?,
        three("skew", Some([0.0; 3]))?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_a_tool_or_deliberately_not() {
        let whole = schema_for!(StudioCommand).to_value();
        let all: Vec<&str> = whole["oneOf"].as_array().unwrap().iter().map(|v| command_name(v).unwrap()).collect();
        assert!(all.len() > 55, "only {} commands", all.len());
        for (name, _) in ABOUT {
            assert!(all.contains(name), "{name} is not a command");
        }
        for name in NOT_FOR_ASSISTANTS {
            assert!(all.contains(name), "{name} is not a command");
        }
        for tool in command_tools() {
            assert!(!tool.description.is_empty(), "{} has no description", tool.name);
            let text = tool.input_schema.to_string();
            assert!(!text.contains("$ref") && !text.contains("ledger"), "{}: {text}", tool.name);
            assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
        }
    }

    #[test]
    fn a_tool_call_becomes_the_command_with_its_place_and_turn() {
        let made = command_from_tool("spawn_entity", &json!({
            "name": "Bale", "kind": "asset_prop", "layer": "permanent", "asset_key": "univ/TRK/AFTON/graf_0x10",
            "transform": {"position": [1.0, 2.0, 3.0], "rotation_deg": [0.0, 90.0, 0.0]}
        }));
        let Ok(StudioCommand::SpawnEntity { transform, .. }) = made else { panic!("{made:?}") };
        assert_eq!(transform, compose_affine_mat4([1.0, 2.0, 3.0], [0.0, 90.0, 0.0], [1.0; 3], [0.0; 3]));
        assert_eq!(command_from_tool("undo", &Value::Null), Ok(StudioCommand::Undo));
    }

    #[test]
    fn negative_wrong_or_forbidden_calls_say_what_is_wrong() {
        let err = |name: &str, args: Value| command_from_tool(name, &args).unwrap_err();
        assert!(err("remove_project_to_trash", json!({"bundle_dir": "/"})).contains("for the person"));
        assert!(err("no_such_tool", json!({})).contains("no_such_tool"));
        assert!(err("delete_entity", json!({})).contains("entity_id"));
        assert!(err("set_entity_transform", json!({"entity_id": 1, "transform": {"scale": [1, 1, 1]}})).contains("position"));
        assert!(err("set_entity_transform", json!({"entity_id": 1, "transform": {"position": [1, 2]}})).contains("three numbers"));
    }
}
