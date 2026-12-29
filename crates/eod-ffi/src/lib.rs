//! Thin C-ABI facade for SwiftUI and WinUI 3 native shells.
//!
//! Zero business logic lives in this crate — every call delegates directly to `eod-core`.

use eod_bridge::{EodSupervisor, SimMode};
use eod_core::{execute_query, StudioCommand, StudioQuery, StudioState};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

/// Opaque thread-safe handle owned by the native UI shell.
pub struct StudioHandle {
    state: Mutex<StudioState>,
    supervisor: Mutex<EodSupervisor>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum LiveBridgeOp {
    ConnectOrLaunch,
    RelaunchAndResync,
    SetSimMode { mode: SimMode },
    PollStatus,
    Stop,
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
    Box::into_raw(Box::new(StudioHandle {
        state: Mutex::new(StudioState::new()),
        supervisor: Mutex::new(EodSupervisor::default()),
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
    let Ok(guard) = h.state.lock() else {
        return to_c_json(err_envelope("studio mutex poisoned"));
    };
    match execute_query(&guard, query) {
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
    let active_track_hint: Option<String> = h
        .state
        .lock()
        .ok()
        .and_then(|st| st.active_template_environment());
    let Ok(mut sup) = h.supervisor.lock() else {
        return to_c_json(err_envelope("supervisor mutex poisoned"));
    };
    let res = match op {
        LiveBridgeOp::ConnectOrLaunch => sup.connect_or_launch(active_track_hint.as_deref()),
        LiveBridgeOp::RelaunchAndResync => sup.relaunch_and_resync(active_track_hint.as_deref()),
        LiveBridgeOp::SetSimMode { mode } => sup.set_sim_mode(mode),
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
