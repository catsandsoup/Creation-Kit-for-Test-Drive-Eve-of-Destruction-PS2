//! Asks the running game what is under the cursor, how high the ground is, and how its camera
//! projects, so the editor never has to guess (`WF2-VIEW-01`).

use crate::live_link::{LiveLinkClient, LiveLinkError};
use eod_core::TrackObjectInfo;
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

/// The game's camera for one picture. World point `p` lands at `(u·p / w·p, v·p / w·p)`, 0 to 1
/// from the top left, with `p` extended by a 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GameView {
    pub u: [f64; 4],
    pub v: [f64; 4],
    pub w: [f64; 4],
    pub eye: [f64; 3],
}

impl GameView {
    /// Direction from the eye through a point of the picture.
    pub fn ray(&self, u: f32, v: f32) -> [f64; 3] {
        let row = |r: &[f64; 4], at: f32| {
            let at = f64::from(at);
            [r[0] - at * self.w[0], r[1] - at * self.w[1], r[2] - at * self.w[2]]
        };
        let (a, b) = (row(&self.u, u), row(&self.v, v));
        let d = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-30);
        let ahead = d[0] * self.w[0] + d[1] * self.w[1] + d[2] * self.w[2];
        d.map(|c| c / if ahead < 0.0 { -len } else { len })
    }

    /// Taking the middle of the picture (half of `w`) off `u` and `v` leaves the pure right and
    /// down axes, scaled by the lens.
    pub fn lens(&self) -> Option<CameraLens> {
        let len = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let off = |a: &[f64; 4]| len([a[0] - 0.5 * self.w[0], a[1] - 0.5 * self.w[1], a[2] - 0.5 * self.w[2]]);
        let half = 0.5 * len([self.w[0], self.w[1], self.w[2]]);
        let (tan_x, tan_y) = (half / off(&self.u), half / off(&self.v));
        let lens = CameraLens {
            fov_deg: (2.0 * tan_y.atan().to_degrees()) as f32,
            aspect: (tan_x / tan_y) as f32,
        };
        (lens.fov_deg.is_finite() && lens.fov_deg > 1.0 && lens.aspect.is_finite() && lens.aspect > 0.1)
            .then_some(lens)
    }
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
    /// True on wide drivable pieces: the ground, rather than a thing standing on it.
    pub is_ground: bool,
    pub view: Option<GameView>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GroundSamples {
    /// One height per asked point; `None` where there is no ground.
    pub heights: Vec<Option<f32>>,
    /// Which way the ground faces at the same points.
    pub normals: Vec<Option<[f32; 3]>>,
}

/// The ground under a point of the picture, through everything that stands on it.
pub fn pick_ground(link: &GameLink, u: f32, v: f32) -> Result<Option<[f32; 3]>, String> {
    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
        return Ok(None);
    }
    let reply = ask(link, &json!({"cmd": "world.raycast", "uv": [u, v], "ground": true}), QUERY_TIMEOUT)?;
    Ok(vec3(reply.get("pos")))
}

/// What lies under picture position `(u, v)`, both 0 to 1 from the top left. Objects being
/// dragged go in `ignore` so they do not block the ground behind them.
pub fn pick_world(link: &GameLink, u: f32, v: f32, ignore: &[u64]) -> Result<WorldHit, String> {
    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
        return Err("the cursor is outside the picture".to_string());
    }
    let reply = ask(link, &json!({"cmd": "world.raycast", "uv": [u, v], "ignore": ignore}), QUERY_TIMEOUT)?;
    let pos = vec3(reply.get("pos"));
    Ok(WorldHit {
        hit: pos.is_some(),
        pos: pos.unwrap_or_default(),
        normal: vec3(reply.get("normal")).unwrap_or([0.0, 1.0, 0.0]),
        distance: reply.get("distance").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        entity_id: reply.get("entity_id").and_then(Value::as_u64).filter(|id| *id != 0),
        is_ground: reply.get("is_ground").and_then(Value::as_bool).unwrap_or(false),
        view: reply.get("view").and_then(|v| GameView::deserialize(v).ok()),
    })
}

/// Points of one question about the ground.
const GROUND_POINTS: usize = 16_384;

/// Ground heights below `from_y` at each `[x, z]`.
pub fn ground_heights(link: &GameLink, points: &[[f32; 2]], from_y: f32) -> Result<GroundSamples, String> {
    let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
    sample_ground(&mut client, points, from_y, QUERY_TIMEOUT)?.map_err(|e| e.to_string())
}

pub(crate) fn ground_heights_on(
    client: &mut LiveLinkClient,
    points: &[[f32; 2]],
    from_y: f32,
    timeout: Duration,
) -> Result<Vec<Option<f32>>, LiveLinkError> {
    // Without an answer from the game a line keeps its own heights.
    Ok(match sample_ground(client, points, from_y, timeout) {
        Ok(found) => found?.heights,
        Err(_) => vec![None; points.len()],
    })
}

/// The outer error is the game's answer, the inner one a broken connection.
fn sample_ground(
    client: &mut LiveLinkClient,
    points: &[[f32; 2]],
    from_y: f32,
    timeout: Duration,
) -> Result<Result<GroundSamples, LiveLinkError>, String> {
    if points.iter().flatten().any(|v| !v.is_finite()) || !from_y.is_finite() {
        return Err("ground positions must be real numbers".to_string());
    }
    let mut out = GroundSamples::default();
    for some in points.chunks(GROUND_POINTS) {
        let flat: Vec<f32> = some.iter().flatten().copied().collect();
        let request = json!({"cmd": "world.ground", "points": flat, "from_y": from_y, "seen": true});
        let reply = match client.send_request(&request, timeout.max(QUERY_TIMEOUT)) {
            Ok(reply) => accepted(reply)?,
            Err(e) => return Ok(Err(e)),
        };
        let list = |key: &str| reply.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        let heights = list("heights");
        if heights.len() != some.len() {
            return Err("the game answered with the wrong number of heights".to_string());
        }
        out.heights.extend(heights.iter().map(|h| h.as_f64().map(|h| h as f32)));
        out.normals.extend(list("normals").iter().map(|n| vec3(Some(n))));
    }
    Ok(Ok(out))
}

/// Shows a see-through copy of an asset where it would land. `None` takes it away.
pub fn preview_asset(link: &GameLink, preview: Option<(&str, Mat4)>) -> Result<(), String> {
    if let Some((key, _)) = preview {
        let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
        client.supply_models(std::iter::once(key), PREVIEW_TIMEOUT).map_err(|e| e.to_string())?;
    }
    let request = match preview {
        Some((key, transform)) => json!({"cmd": "entity.preview", "asset_key": key, "transform": transform}),
        None => json!({"cmd": "entity.preview"}),
    };
    ask(link, &request, PREVIEW_TIMEOUT).map(|_| ())
}

/// What the mouse does with a car. The game keeps a held car under the cursor by itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CarHold {
    /// Takes the nearest car under this point of the picture, if nothing stands in front of it.
    Grab(f32, f32),
    Move(f32, f32),
    /// Lets go, with the speed of the hand or standing still.
    Drop { throw: bool },
}

/// Returns the slot of the car being held, or just let go.
pub fn hold_car(link: &GameLink, how: CarHold) -> Result<Option<u32>, String> {
    let request = match how {
        CarHold::Grab(u, v) => json!({"cmd": "car.grab", "uv": [u, v]}),
        CarHold::Move(u, v) => json!({"cmd": "car.drag", "uv": [u, v]}),
        CarHold::Drop { throw } => json!({"cmd": "car.drop", "throw": throw}),
    };
    let reply = ask(link, &request, QUERY_TIMEOUT)?;
    Ok(reply.get("slot").and_then(Value::as_u64).map(|s| s as u32))
}

/// Replaces every line and outline the editor shows in the running game.
pub fn show_marks(link: &GameLink, marks: &Value) -> Result<(), String> {
    let mut request = marks.clone();
    request["cmd"] = json!("scene.marks");
    ask(link, &request, QUERY_TIMEOUT).map(|_| ())
}

/// The box around an object where the game shows it now.
pub fn entity_bounds(link: &GameLink, entity_id: u64) -> Result<([f32; 3], [f32; 3]), String> {
    let reply = ask(link, &json!({"cmd": "entity.bounds", "entity_id": entity_id}), QUERY_TIMEOUT)?;
    vec3(reply.get("min")).zip(vec3(reply.get("max"))).ok_or_else(|| "the game sent an unusable box".to_string())
}

/// Every object of the track the game is running, and the name of that track.
pub fn track_objects(link: &GameLink) -> Result<(String, Vec<TrackObjectInfo>), String> {
    #[derive(Deserialize)]
    struct Reply {
        track: String,
        objects: Vec<TrackObjectInfo>,
    }
    let reply = ask(link, &json!({"cmd": "scene.objects"}), PREVIEW_TIMEOUT)?;
    let reply = Reply::deserialize(&reply).map_err(|e| format!("the game sent an unusable object list: {e}"))?;
    Ok((reply.track, reply.objects))
}

/// The camera the game is drawing with right now.
pub fn game_view(link: &GameLink) -> Result<GameView, String> {
    let reply = ask(link, &json!({"cmd": "world.view"}), QUERY_TIMEOUT)?;
    GameView::deserialize(&reply).map_err(|_| "the game sent an unusable camera".to_string())
}

fn ask(link: &GameLink, request: &Value, timeout: Duration) -> Result<Value, String> {
    let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
    accepted(client.send_request(request, timeout).map_err(|e| e.to_string())?)
}

fn accepted(reply: Value) -> Result<Value, String> {
    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(reply);
    }
    Err(reply
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("the game did not answer")
        .to_string())
}

fn vec3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}
