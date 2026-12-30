//! `live-track-check`: the track's own objects of every kind, near and far, are found by
//! the cursor, and can be moved, deleted and brought back.

use crate::live_edit_smoke::{run_live, Session};
use anyhow::{ensure, Context, Result};
use eod_bridge::set_freecam;
use eod_core::StudioCommand;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

const KINDS: [&str; 4] = ["scenery", "display", "breakable", "fixed"];
const PER_GROUP: usize = 6;
/// How far up a moved object is taken, at least: clear of everything on the track.
const LIFT_M: f32 = 60.0;

struct Target {
    number: u32,
    entity_id: u64,
    name: String,
    min: [f32; 3],
    max: [f32; 3],
}

impl Target {
    fn middle(&self) -> [f32; 3] {
        [0, 1, 2].map(|k| 0.5 * (self.min[k] + self.max[k]))
    }

    fn size(&self) -> f32 {
        (0..3).map(|k| (self.max[k] - self.min[k]).powi(2)).sum::<f32>().sqrt()
    }
}

pub fn cmd_live_track_check(args: &[String]) -> Result<()> {
    let chosen = args.windows(2).find(|w| w[0] == "--kinds").map_or(KINDS.join(","), |w| w[1].clone());
    let kinds: Vec<&str> = chosen.split(',').collect();
    ensure!(kinds.iter().all(|k| KINDS.contains(k)), "`--kinds` takes a list of {KINDS:?}");
    run_live(args, |s, port| check_track_objects(s, port, &kinds))
}

fn check_track_objects(s: &Session, port: u16, kinds: &[&str]) -> Result<Value> {
    let car = s.first_car()?;
    let far_from_car = |t: &Target| (t.middle()[0] - car[0]).hypot(t.middle()[2] - car[2]);
    // The game places what drives or flies around only once it has drawn it.
    for (x, z) in [(0.0, -150.0), (150.0, 0.0), (0.0, 150.0), (-150.0, 0.0)] {
        for yaw in [0.0, 3.14] {
            set_freecam(port, true, Some(([x, 150.0, z], yaw, -1.0)), Duration::from_secs(2))?;
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    let mut result = json!({"ok": true});
    for &kind in kinds {
        let mut all = targets(s, kind)?;
        ensure!(!all.is_empty(), "the scene lists no {kind} objects of the track");
        all.sort_by(|a, b| far_from_car(a).total_cmp(&far_from_car(b)));
        let spread = |list: &[Target]| -> Vec<u32> {
            list.iter().step_by((list.len() / PER_GROUP).max(1)).take(PER_GROUP).map(|t| t.number).collect()
        };
        // The nearer half and the farther half of the track.
        let half = all.len().div_ceil(2);
        for (range, numbers) in [("near", spread(&all[..half])), ("far", spread(&all[half..]))] {
            let (mut found, mut missed) = (0, Vec::new());
            for number in &numbers {
                let Some(t) = locate(s, port, kind, *number)? else { continue };
                if !find(s, port, &t)? {
                    missed.push(t.name.clone());
                    continue;
                }
                found += 1;
                if found <= 2 {
                    move_delete_and_restore(s, port, &t).with_context(|| format!("{kind} object {}", t.name))?;
                }
            }
            // Something may stand in front of one of them from every side we look.
            ensure!(missed.len() <= 1, "the cursor missed {range} {kind} objects: {missed:?}");
            result[kind][range] = json!({"found": found, "of": numbers.len()});
        }
    }
    Ok(result)
}

fn move_delete_and_restore(s: &Session, port: u16, t: &Target) -> Result<()> {
    let home = s.transform(t.entity_id)?;
    // Out of the picture when looking at the old place from above.
    let lift = LIFT_M.max(3.0 * t.size());
    let mut lifted = home;
    lifted[13] += lift;
    let up = Target {
        name: t.name.clone(),
        min: [t.min[0], t.min[1] + lift, t.min[2]],
        max: [t.max[0], t.max[1] + lift, t.max[2]],
        ..*t
    };
    let applied = |r: eod_bridge::DeltaSyncReport| {
        ensure!(r.failed_count == 0, "the game refused: {:?}", r.problems);
        Ok(())
    };
    applied(s.edit(StudioCommand::SetEntityTransform { entity_id: t.entity_id, transform: lifted })?)?;
    ensure!(find(s, port, &up)?, "it is not where it was moved to");
    ensure!(leaves(s, port, t)?, "it is still found where it was moved from");
    applied(s.edit(StudioCommand::Undo)?)?;
    ensure!(find(s, port, t)?, "Undo did not bring it back");
    applied(s.edit(StudioCommand::DeleteEntity { entity_id: t.entity_id })?)?;
    ensure!(leaves(s, port, t)?, "it is still there after deleting it");
    applied(s.edit(StudioCommand::Undo)?)?;
    ensure!(find(s, port, t)?, "Undo did not bring the deleted object back");
    Ok(())
}

/// Where the object is now. The game follows things that drive or fly around only while it draws
/// them, so those are looked at again first.
fn locate(s: &Session, port: u16, kind: &str, number: u32) -> Result<Option<Target>> {
    let mut at = targets(s, kind)?.into_iter().find(|t| t.number == number);
    for _ in 0..if kind == "display" { 2 } else { 0 } {
        let Some(t) = &at else { break };
        look(port, t, 0.0, -0.35)?;
        at = targets(s, kind)?.into_iter().find(|t| t.number == number);
    }
    Ok(at)
}

fn look(port: u16, t: &Target, yaw: f32, pitch: f32) -> Result<()> {
    let (mid, away) = (t.middle(), t.size().max(2.0) * 1.1);
    let ahead = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
    let eye = [0, 1, 2].map(|k| mid[k] - ahead[k] * away);
    set_freecam(port, true, Some((eye, yaw, pitch)), Duration::from_secs(2))?;
    std::thread::sleep(Duration::from_millis(70));
    Ok(())
}

/// Looks at the object from four sides and above until the cursor finds it.
fn find(s: &Session, port: u16, t: &Target) -> Result<bool> {
    for (yaw, pitch) in [(0.0f32, -0.35f32), (3.1, -0.35), (1.57, -0.35), (-1.57, -0.35), (0.0, -1.4)] {
        look(port, t, yaw, pitch)?;
        for (u, v) in [(0.5, 0.5), (0.46, 0.54), (0.54, 0.47), (0.5, 0.42), (0.5, 0.58)] {
            if s.entity_at(u, v)? == Some(t.entity_id) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Physical objects go with the game's next picture, so a busy computer gets a moment.
fn leaves(s: &Session, port: u16, t: &Target) -> Result<bool> {
    for _ in 0..3 {
        if !find(s, port, t)? {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(false)
}

/// The scene's entities for one kind of track object, where the game has them this moment.
fn targets(s: &Session, kind: &str) -> Result<Vec<Target>> {
    let reply = {
        let mut link = s.link.lock().map_err(|_| anyhow::anyhow!("link lock poisoned"))?;
        link.send_request(&json!({"cmd": "scene.objects"}), Duration::from_secs(5))?
    };
    let ids: HashMap<u32, u64> = {
        let studio = s.studio.lock().expect("studio lock");
        let entities = &studio.scene().context("no scene")?.entities;
        entities.iter().filter_map(|e| Some((e.retail_object?.model_offset, e.id))).collect()
    };
    let corner = |o: &Value, key: &str| [0, 1, 2].map(|k| o[key][k].as_f64().unwrap_or(f64::NAN) as f32);
    // Everything the running race has standing around must be in the list at all.
    ensure!(reply["unlisted"] == 0, "{} objects of this race cannot be edited", reply["unlisted"]);
    let list = reply["objects"].as_array().context("no object list")?.iter();
    let ours = list.filter(|o| (if o["fixed"] == true { o["fixed"] == (kind == "fixed") } else { o["kind"] == kind }) && o["in_race"] == true && o["placed"] == true);
    let mut out = Vec::new();
    for o in ours {
        let number = o["number"].as_u64().context("no number")? as u32;
        let t = Target {
            number,
            entity_id: *ids.get(&number).with_context(|| format!("{} is not in the scene", o["name"]))?,
            name: o["name"].as_str().unwrap_or("?").to_string(),
            min: corner(o, "min"),
            max: corner(o, "max"),
        };
        // Only what has a body to click: lights and sounds without one are left out.
        if t.size().is_finite() && t.size() > 0.3 && t.size() < 150.0 {
            out.push(t);
        }
    }
    Ok(out)
}
