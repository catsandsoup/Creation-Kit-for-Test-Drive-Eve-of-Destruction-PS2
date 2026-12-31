//! Thin C-ABI facade for SwiftUI and WinUI 3 native shells.
//!
//! Zero business logic lives in this crate — every call delegates directly to `eod-core`.

use eod_bridge::{AgentChat, AgentDesk, AgentOp, Canvas, CanvasOp, EodSupervisor, FreecamHandle, GameLink, LobbyOp, SimMode};
use eod_core::{execute_query, picture_query, StudioCommand, StudioQuery, StudioQueryResponse, StudioState};
use {eod_plugin_api as _, eod_telemetry as _, eod_updater as _};
use eod_viewport::{build_overlay_frame, FreecamPose};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::{Arc, Mutex};

/// Opaque thread-safe handle owned by the native UI shell.
pub struct StudioHandle {
    /// First, so that a working assistant is stopped before anything it uses goes away.
    agent: AgentChat,
    state: Arc<Mutex<StudioState>>,
    supervisor: Arc<Mutex<EodSupervisor>>,
    freecam: FreecamHandle,
    game: GameLink,
    canvas: Canvas,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum LiveBridgeOp {
    ConnectOrLaunch,
    RelaunchAndResync,
    SetSimMode { mode: SimMode },
    SetFreecamPose { pos: [f32; 3], yaw: f32, pitch: f32 },
    SendDriveInput { focused: bool, vk_keys: Vec<u8> },
    FlushDeltas,
    ResyncScene,
    QueryRaceCars,
    SetCarPose {
        slot: u32,
        pos: [f32; 3],
        #[serde(default)]
        vel: Option<[f32; 3]>,
        #[serde(default = "default_true")]
        zero_vel: bool,
    },
    InspectClick { x: i32, y: i32 },
    PollStatus,
    Stop,
    Lobby { request: LobbyOp },
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct OverlayRequest {
    camera: FreecamPose,
    #[serde(default)]
    selected_entity_id: Option<u64>,
    #[serde(default)]
    hot_handle: Option<usize>,
    aspect: f32,
}

#[derive(Serialize)]
struct FfiEnvelope<T: Serialize> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[no_mangle]
pub extern "C" fn eod_studio_new() -> *mut StudioHandle {
    let sup = EodSupervisor::default();
    let freecam = sup.freecam_handle();
    let game = sup.game_link();
    let state = Arc::new(Mutex::new(StudioState::new()));
    let supervisor = Arc::new(Mutex::new(sup));
    Box::into_raw(Box::new(StudioHandle {
        agent: AgentChat::new(AgentDesk::new(Arc::clone(&state), Arc::clone(&supervisor))),
        state,
        supervisor,
        freecam,
        game,
        canvas: Canvas::default(),
    }))
}

/// # Safety
/// `handle` must be a valid pointer returned by `eod_studio_new` and not freed previously.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_free(handle: *mut StudioHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// # Safety
/// `handle` must be valid and `cmd_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_dispatch_json(
    handle: *mut StudioHandle,
    cmd_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let raw = match cstr_to_str(cmd_json) {
        Ok(s) => s,
        Err(e) => return to_c_json(err_envelope(&e)),
    };
    let cmd: StudioCommand = match serde_json::from_str(raw) {
        Ok(c) => c,
        Err(e) => return to_c_json(err_envelope(&format!("invalid StudioCommand JSON: {e}"))),
    };
    let Ok(mut guard) = h.state.lock() else {
        return to_c_json(err_envelope("studio mutex poisoned"));
    };
    match guard.dispatch(cmd) {
        Ok(outcome) => to_c_json(FfiEnvelope {
            ok: true,
            data: Some(outcome),
            error: None,
        }),
        Err(e) => to_c_json(err_envelope(&e.to_string())),
    }
}

/// # Safety
/// `handle` must be valid and `query_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_query_json(
    handle: *mut StudioHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let raw = match cstr_to_str(query_json) {
        Ok(s) => s,
        Err(e) => return to_c_json(err_envelope(&e)),
    };
    let query: StudioQuery = match serde_json::from_str(raw) {
        Ok(q) => q,
        Err(e) => return to_c_json(err_envelope(&format!("invalid StudioQuery JSON: {e}"))),
    };
    // Pictures need no project, so they are made without holding up editing.
    let answer = picture_query(&query).unwrap_or_else(|| match h.state.lock() {
        Ok(guard) => execute_query(&guard, query),
        Err(_) => Err("studio mutex poisoned".into()),
    });
    match answer {
        Ok(resp) => to_c_json(FfiEnvelope {
            ok: true,
            data: Some(resp),
            error: None,
        }),
        Err(e) => to_c_json(err_envelope(&e)),
    }
}

/// # Safety
/// `handle` must be valid and `req_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_live_json(
    handle: *mut StudioHandle,
    req_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let raw = match cstr_to_str(req_json) {
        Ok(s) => s,
        Err(e) => return to_c_json(err_envelope(&e)),
    };
    let op: LiveBridgeOp = match serde_json::from_str(raw) {
        Ok(o) => o,
        Err(e) => return to_c_json(err_envelope(&format!("invalid LiveBridgeOp JSON: {e}"))),
    };
    // Fast-path: single-slot latest-pose coalescing without locking `supervisor` or `state`.
    if let LiveBridgeOp::SetFreecamPose { pos, yaw, pitch } = op {
        return match h.freecam.push_pose(pos, yaw, pitch) {
            Ok(()) => to_c_json(FfiEnvelope { ok: true, data: Some(true), error: None }),
            Err(e) => to_c_json(err_envelope(&e.to_string())),
        };
    }
    let (environment, bundle) = h
        .state
        .lock()
        .map(|st| (st.active_environment(), st.bundle_dir().map(std::path::Path::to_path_buf)))
        .unwrap_or_default();
    let Ok(mut sup) = h.supervisor.lock() else {
        return to_c_json(err_envelope("supervisor mutex poisoned"));
    };
    let res = match op {
        LiveBridgeOp::ConnectOrLaunch => sup.connect_or_launch(&environment),
        LiveBridgeOp::RelaunchAndResync => sup.relaunch_and_resync(&environment),
        LiveBridgeOp::SetSimMode { mode } => sup.set_sim_mode(mode),
        LiveBridgeOp::SetFreecamPose { pos, yaw, pitch } => {
            match sup.stream_freecam_pose(pos, yaw, pitch) {
                Ok(()) => return to_c_json(FfiEnvelope { ok: true, data: Some(true), error: None }),
                Err(e) => return to_c_json(err_envelope(&e)),
            }
        }
        LiveBridgeOp::SendDriveInput { focused, vk_keys } => {
            match sup.send_drive_keys(focused, &vk_keys) {
                Ok(sent) => return to_c_json(FfiEnvelope { ok: true, data: Some(sent), error: None }),
                Err(e) => return to_c_json(err_envelope(&e)),
            }
        }
        LiveBridgeOp::FlushDeltas => {
            let deltas = h
                .state
                .lock()
                .map(|mut st| st.take_pending_deltas())
                .unwrap_or_default();
            match sup.flush_deltas(bundle.as_deref(), &deltas) {
                Ok(report) => return to_c_json(FfiEnvelope { ok: true, data: Some(report), error: None }),
                Err(e) => return to_c_json(err_envelope(&e)),
            }
        }
        LiveBridgeOp::ResyncScene => {
            match sup.sync_whole_scene(&h.state) {
                Ok(report) => return to_c_json(FfiEnvelope { ok: true, data: Some(report), error: None }),
                Err(e) => return to_c_json(err_envelope(&e)),
            }
        }
        LiveBridgeOp::QueryRaceCars => match sup.query_race_cars() {
            Ok(cars) => return to_c_json(FfiEnvelope { ok: true, data: Some(cars), error: None }),
            Err(e) => return to_c_json(err_envelope(&e)),
        },
        LiveBridgeOp::SetCarPose { slot, pos, vel, zero_vel } => {
            match sup.set_car_pose(slot, pos, vel, zero_vel) {
                Ok(()) => return to_c_json(FfiEnvelope { ok: true, data: Some(true), error: None }),
                Err(e) => return to_c_json(err_envelope(&e)),
            }
        }
        LiveBridgeOp::InspectClick { x, y } => match sup.inspect_click(x, y) {
            Ok(val) => return to_c_json(FfiEnvelope { ok: true, data: Some(val), error: None }),
            Err(e) => return to_c_json(err_envelope(&e)),
        },
        LiveBridgeOp::Lobby { request } => sup.run_lobby(request, &environment),
        LiveBridgeOp::PollStatus => Ok(sup.poll_status()),
        LiveBridgeOp::Stop => {
            sup.stop();
            Ok(sup.poll_status())
        }
    };
    match res {
        Ok(status) => to_c_json(FfiEnvelope {
            ok: true,
            data: Some(status),
            error: None,
        }),
        Err(e) => to_c_json(err_envelope(&e)),
    }
}

/// # Safety
/// `handle` must be valid and `req_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_overlay_json(
    handle: *mut StudioHandle,
    req_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let raw = match cstr_to_str(req_json) {
        Ok(s) => s,
        Err(e) => return to_c_json(err_envelope(&e)),
    };
    let req: OverlayRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(e) => return to_c_json(err_envelope(&format!("invalid OverlayRequest JSON: {e}"))),
    };
    let Ok(guard) = h.state.lock() else {
        return to_c_json(err_envelope("studio mutex poisoned"));
    };
    let snap = match execute_query(&guard, StudioQuery::ActiveSceneSnapshot) {
        Ok(StudioQueryResponse::SceneSnapshot { snapshot }) => snapshot,
        Ok(_) => return to_c_json(err_envelope("unexpected query response")),
        Err(e) => return to_c_json(err_envelope(&e)),
    };
    let frame = build_overlay_frame(&snap, &req.camera, req.selected_entity_id, req.hot_handle, req.aspect);
    to_c_json(FfiEnvelope {
        ok: true,
        data: Some(frame),
        error: None,
    })
}

/// Runs one Scene View mouse action. Waits for the game, so call it off the main thread.
///
/// # Safety
/// `handle` must be valid and `op_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_canvas_json(
    handle: *mut StudioHandle,
    op_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let op = cstr_to_str(op_json)
        .and_then(|raw| serde_json::from_str::<CanvasOp>(raw).map_err(|e| format!("invalid CanvasOp JSON: {e}")));
    match op.and_then(|op| h.canvas.run(op, &h.state, &h.game)) {
        Ok(reply) => to_c_json(FfiEnvelope { ok: true, data: Some(reply), error: None }),
        Err(e) => to_c_json(err_envelope(&e)),
    }
}

/// Runs one action of the assistant chat.
///
/// # Safety
/// `handle` must be valid and `op_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn eod_studio_agent_json(
    handle: *mut StudioHandle,
    op_json: *const c_char,
) -> *mut c_char {
    let Some(h) = handle.as_ref() else {
        return to_c_json(err_envelope("null StudioHandle"));
    };
    let op = cstr_to_str(op_json)
        .and_then(|raw| serde_json::from_str::<AgentOp>(raw).map_err(|e| format!("invalid AgentOp JSON: {e}")));
    match op.and_then(|op| h.agent.run(op)) {
        Ok(status) => to_c_json(FfiEnvelope { ok: true, data: Some(status), error: None }),
        Err(e) => to_c_json(err_envelope(&e)),
    }
}

/// # Safety
/// `ptr` must be a pointer returned by `eod_studio_*_json` and not freed previously.
#[no_mangle]
pub unsafe extern "C" fn eod_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err("null C string".to_string());
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map_err(|e| format!("invalid UTF-8: {e}"))
}

fn err_envelope(msg: &str) -> FfiEnvelope<()> {
    FfiEnvelope {
        ok: false,
        data: None,
        error: Some(msg.to_string()),
    }
}

fn to_c_json<T: Serialize>(val: FfiEnvelope<T>) -> *mut c_char {
    let s = serde_json::to_string(&val)
        .unwrap_or_else(|_| r#"{"ok":false,"error":"serialization failed"}"#.to_string());
    CString::new(s)
        .unwrap_or_else(|_| CString::new(r#"{"ok":false,"error":"nul in json"}"#).unwrap())
        .into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_detect_retail_roundtrip() {
        unsafe {
            let h = eod_studio_new();
            let q = CString::new(r#"{"query":"detect_retail"}"#).unwrap();
            let resp_ptr = eod_studio_query_json(h, q.as_ptr());
            let resp = CStr::from_ptr(resp_ptr).to_str().unwrap().to_string();
            eod_string_free(resp_ptr);
            eod_studio_free(h);
            assert!(resp.contains(r#""ok":true"#));
        }
    }
}
