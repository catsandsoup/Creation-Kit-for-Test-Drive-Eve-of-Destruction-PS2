//! Asks the running game what is under the cursor, how high the ground is, and how its camera
//! projects, so the editor never has to guess (`WF2-VIEW-01`).

use crate::live_link::LiveLinkClient;
use eod_formats::Mat4;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const QUERY_TIMEOUT: Duration = Duration::from_millis(400);
/// A first preview may have to load a retail archive.
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(10);

/// Shared connection to the running game.
pub type GameLink = Arc<Mutex<LiveLinkClient>>;

/// How the game's camera projects the track onto the picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraLens {
    /// Vertical opening angle.
    pub fov_deg: f32,
    /// Width over height of the projection. The retail game stretches its picture, so this
    /// differs from the picture's own shape.
    pub aspect: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldHit {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
    /// Scene entity under the cursor, if it is one the editor knows.
    pub entity_id: Option<u64>,
    /// False when the cursor points at the sky.
    pub hit: bool,
    pub lens: Option<CameraLens>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GroundSamples {
    /// One height per asked point; `None` where there is no ground.
    pub heights: Vec<Option<f32>>,
}

/// What lies under picture position `(u, v)`, both 0 to 1 from the top left. Objects being
/// dragged go in `ignore` so they do not block the ground behind them.
pub fn pick_world(link: &GameLink, u: f32, v: f32, ignore: &[u64]) -> Result<WorldHit, String> {
    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
        return Err("the cursor is outside the picture".to_string());
    }
    let reply = ask(link, &json!({"cmd": "world.raycast", "uv": [u, v], "ignore": ignore}), QUERY_TIMEOUT)?;
    let lens = reply.get("view").and_then(lens_from_view);
    let pos = vec3(reply.get("pos"));
    Ok(WorldHit {
        hit: pos.is_some(),
        pos: pos.unwrap_or_default(),
        normal: vec3(reply.get("normal")).unwrap_or([0.0, 1.0, 0.0]),
        distance: reply.get("distance").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        entity_id: reply.get("entity_id").and_then(Value::as_u64).filter(|id| *id != 0),
        lens,
    })
}

/// Ground heights below `from_y` at each `[x, z]`.
pub fn ground_heights(link: &GameLink, points: &[[f32; 2]], from_y: f32) -> Result<GroundSamples, String> {
    if points.iter().flatten().any(|v| !v.is_finite()) || !from_y.is_finite() {
        return Err("ground positions must be real numbers".to_string());
    }
    let flat: Vec<f32> = points.iter().flatten().copied().collect();
    let reply = ask(link, &json!({"cmd": "world.ground", "points": flat, "from_y": from_y}), QUERY_TIMEOUT)?;
    let heights: Vec<Option<f32>> = reply
        .get("heights")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|h| h.as_f64().map(|h| h as f32)).collect())
        .unwrap_or_default();
    if heights.len() != points.len() {
        return Err("the game answered with the wrong number of heights".to_string());
    }
    Ok(GroundSamples { heights })
}

/// Shows a see-through copy of an asset where it would land. `None` takes it away.
pub fn preview_asset(link: &GameLink, preview: Option<(&str, Mat4)>) -> Result<(), String> {
    let request = match preview {
        Some((key, transform)) => json!({"cmd": "entity.preview", "asset_key": key, "transform": transform}),
        None => json!({"cmd": "entity.preview"}),
    };
    ask(link, &request, PREVIEW_TIMEOUT).map(|_| ())
}

/// The projection the game is drawing with right now.
pub fn camera_lens(link: &GameLink) -> Result<CameraLens, String> {
    let reply = ask(link, &json!({"cmd": "world.view"}), QUERY_TIMEOUT)?;
    lens_from_view(&reply).ok_or_else(|| "the game sent an unusable camera".to_string())
}

fn ask(link: &GameLink, request: &Value, timeout: Duration) -> Result<Value, String> {
    let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
    let reply = client.send_request(request, timeout).map_err(|e| e.to_string())?;
    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(reply);
    }
    Err(reply
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("the game did not answer")
        .to_string())
}

/// The rows give picture position as `(u·p / w·p, v·p / w·p)`. Taking the middle of the picture
/// (half of `w`) off `u` and `v` leaves the pure right and down axes, scaled by the lens.
fn lens_from_view(view: &Value) -> Option<CameraLens> {
    let row = |k: &str| -> Option<[f32; 3]> {
        let r = view.get(k)?.as_array()?;
        Some([r.first()?.as_f64()? as f32, r.get(1)?.as_f64()? as f32, r.get(2)?.as_f64()? as f32])
    };
    let (u, v, w) = (row("u")?, row("v")?, row("w")?);
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let off_center = |a: [f32; 3]| len([a[0] - 0.5 * w[0], a[1] - 0.5 * w[1], a[2] - 0.5 * w[2]]);
    let half = 0.5 * len(w);
    let (tan_x, tan_y) = (half / off_center(u), half / off_center(v));
    let lens = CameraLens { fov_deg: 2.0 * tan_y.atan().to_degrees(), aspect: tan_x / tan_y };
    (lens.fov_deg.is_finite() && lens.fov_deg > 1.0 && lens.aspect.is_finite() && lens.aspect > 0.1)
        .then_some(lens)
}

fn vec3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}
