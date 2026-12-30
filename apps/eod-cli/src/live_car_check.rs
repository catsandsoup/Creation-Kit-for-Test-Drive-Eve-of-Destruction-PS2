//! Part of `live-edit-smoke`: a car taken with the mouse stays under the cursor, stands still
//! there, and leaves with the speed of the hand and no more.

use crate::live_edit_smoke::Session;
use anyhow::{ensure, Context, Result};
use eod_bridge::{game_view, set_freecam, CanvasOp, GameView, LiveCarState, SimMode};
use serde_json::{json, Value};
use std::time::Duration;

/// How far a held car may be from where the cursor has it, in parts of the picture.
const LOOSE: f32 = 0.02;
const FASTEST_THROW: f32 = 25.0;

pub fn check_car_grab(s: &mut Session, port: u16) -> Result<Value> {
    let link = |e: String| anyhow::anyhow!(e);
    s.game.set_sim_mode(SimMode::EditLive).map_err(link)?;
    let slot = cars(s)?.iter().find(|c| c.human).context("no player car")?.slot;
    let start = car(s, slot)?.pos;
    let eye = [start[0], start[1] + 5.0, start[2] - 14.0];
    set_freecam(port, true, Some((eye, 0.0, -0.3)), Duration::from_secs(2))?;
    std::thread::sleep(Duration::from_millis(300));
    let view = game_view(&s.link).map_err(link)?;

    // Slowly to the side and back, with stops, while the race goes on.
    let from = on_picture(&view, car(s, slot)?.pos).context("the car is not in the picture")?;
    let taken = s.canvas(CanvasOp::Press { u: from.0, v: from.1 })?.car_slot;
    ensure!(taken == Some(slot), "pressing on car {slot} took {taken:?}");
    let grip = on_picture(&view, car(s, slot)?.pos).context("the car left the picture when taken")?;
    let (mut worst, mut fastest) = (0.0f32, 0.0f32);
    for step in 1..=40 {
        let along = 0.25 * (step as f32 / 40.0 * std::f32::consts::PI).sin();
        let (u, v) = (from.0 + along, from.1 - 0.4 * along);
        let held = s.canvas(CanvasOp::DragCar { u, v })?.car_slot;
        ensure!(held == Some(slot), "the game let go of the car during the drag");
        let now = car(s, slot)?;
        let at = on_picture(&view, now.pos).context("the held car left the picture")?;
        worst = worst.max((at.0 - grip.0 - along).hypot(at.1 - grip.1 + 0.4 * along));
        fastest = fastest.max(speed(&now));
    }
    ensure!(worst < LOOSE, "the held car strayed {worst:.3} of the picture from the cursor");
    ensure!(fastest < 1.0, "the held car still had {fastest:.1} m/s");
    std::thread::sleep(Duration::from_millis(400));
    let rested = car(s, slot)?;
    ensure!(speed(&rested) < 1.0, "the car moves while the mouse rests");
    s.canvas(CanvasOp::EndDrag { cancel: false })?;
    std::thread::sleep(Duration::from_millis(700));
    let put_down = level_distance(car(s, slot)?.pos, rested.pos);
    ensure!(put_down < 3.0, "a car set down gently went {put_down:.1} m away");

    // A quick flick to the right.
    let from = on_picture(&view, car(s, slot)?.pos).context("the car is not in the picture")?;
    ensure!(s.canvas(CanvasOp::Press { u: from.0, v: from.1 })?.car_slot == Some(slot), "the second press missed");
    for step in 1..=8 {
        s.canvas(CanvasOp::DragCar { u: from.0 + step as f32 * 0.03, v: from.1 - step as f32 * 0.01 })?;
    }
    s.canvas(CanvasOp::EndDrag { cancel: false })?;
    let thrown = car(s, slot)?;
    let throw = speed(&thrown);
    ensure!(thrown.vel[0] > 1.0, "the car was not thrown to the right: {:?}", thrown.vel);
    ensure!(throw < FASTEST_THROW + 2.0, "the car flew off at {throw:.0} m/s");
    std::thread::sleep(Duration::from_millis(1000));
    let flew = level_distance(car(s, slot)?.pos, thrown.pos);
    ensure!(flew < FASTEST_THROW * 1.5, "the thrown car went {flew:.0} m in a second");

    // When the editor falls silent, the game does not hold on for ever.
    let from = on_picture(&view, car(s, slot)?.pos).unwrap_or((0.5, 0.5));
    if s.canvas(CanvasOp::Press { u: from.0, v: from.1 })?.car_slot.is_some() {
        std::thread::sleep(Duration::from_millis(1800));
        let still = s.canvas(CanvasOp::DragCar { u: 0.5, v: 0.5 })?.car_slot;
        ensure!(still.is_none(), "the game still holds a car nobody is moving");
        s.canvas(CanvasOp::EndDrag { cancel: true })?;
    }
    s.game.set_sim_mode(SimMode::EditPaused).map_err(link)?;
    Ok(json!({"strays": worst, "throw_m_s": throw, "flew_m": flew}))
}

fn cars(s: &Session) -> Result<Vec<LiveCarState>> {
    s.game.query_race_cars().map_err(anyhow::Error::msg)
}

fn car(s: &Session, slot: u32) -> Result<LiveCarState> {
    cars(s)?.into_iter().find(|c| c.slot == slot).context("the car is gone")
}

fn speed(c: &LiveCarState) -> f32 {
    c.vel.iter().map(|v| v * v).sum::<f32>().sqrt()
}

fn level_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

pub fn on_picture(view: &GameView, p: [f32; 3]) -> Option<(f32, f32)> {
    let row = |r: &[f64; 4]| r[0] * f64::from(p[0]) + r[1] * f64::from(p[1]) + r[2] * f64::from(p[2]) + r[3];
    let w = row(&view.w);
    let at = ((row(&view.u) / w) as f32, (row(&view.v) / w) as f32);
    (w > 0.0 && (0.0..=1.0).contains(&at.0) && (0.0..=1.0).contains(&at.1)).then_some(at)
}
