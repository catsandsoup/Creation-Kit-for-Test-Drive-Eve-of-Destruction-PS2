//! Live AI/player car picking, grabbing & throwing (`race.cars` + `car.pose`) and
//! `inspect.click` retail world picking over `LiveLinkClient`.

use crate::live_link::{LiveLinkClient, LiveLinkError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveCarState {
    pub slot: u32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub damage: f32,
    pub wrecked: bool,
    pub human: bool,
}

impl LiveLinkClient {
    /// Queries all active cars (`{"cmd":"race.cars"}`) for live AI car picking & grabbing.
    pub fn query_race_cars(&mut self, timeout: Duration) -> Result<Vec<LiveCarState>, LiveLinkError> {
        let resp = self.send_request(&json!({ "cmd": "race.cars" }), timeout)?;
        let mut out = Vec::new();
        if let Some(arr) = resp.get("cars").and_then(Value::as_array) {
            for row in arr {
                let Some(cols) = row.as_array() else { continue };
                if cols.len() < 13 {
                    continue;
                }
                let slot = cols[0].as_u64().unwrap_or(0) as u32;
                let pos = [
                    cols[1].as_f64().unwrap_or(0.0) as f32,
                    cols[2].as_f64().unwrap_or(0.0) as f32,
                    cols[3].as_f64().unwrap_or(0.0) as f32,
                ];
                let vel = [
                    cols[4].as_f64().unwrap_or(0.0) as f32,
                    cols[5].as_f64().unwrap_or(0.0) as f32,
                    cols[6].as_f64().unwrap_or(0.0) as f32,
                ];
                let damage = cols[8].as_f64().unwrap_or(0.0) as f32;
                let wrecked = cols[9].as_bool().unwrap_or(false);
                let human = cols[12].as_bool().unwrap_or(false);
                out.push(LiveCarState {
                    slot,
                    pos,
                    vel,
                    damage,
                    wrecked,
                    human,
                });
            }
        }
        Ok(out)
    }

    /// Moves/grabs/throws a live car (`{"cmd":"car.pose"}`) with optional throw velocity.
    pub fn set_car_pose(
        &mut self,
        slot: u32,
        pos: [f32; 3],
        vel: Option<[f32; 3]>,
        zero_vel: bool,
        timeout: Duration,
    ) -> Result<Value, LiveLinkError> {
        if !pos.iter().all(|v| v.is_finite()) {
            return Err(LiveLinkError::InvalidFrameLength(0));
        }
        let mut req = json!({
            "cmd": "car.pose",
            "slot": slot,
            "pos": pos,
            "zero_vel": zero_vel,
        });
        if let Some(v) = vel {
            if !v.iter().all(|c| c.is_finite()) {
                return Err(LiveLinkError::InvalidFrameLength(0));
            }
            req["vel"] = json!(v);
            req["zero_vel"] = json!(false);
        }
        self.send_request(&req, timeout)
    }

    /// Triggers `eod-recomp`'s built-in `inspect.click` at pixel `(x, y)` for retail world picking.
    pub fn inspect_click(&mut self, x: i32, y: i32, timeout: Duration) -> Result<Value, LiveLinkError> {
        self.send_request(&json!({ "cmd": "inspect.click", "x": x, "y": y }), timeout)
    }
}
