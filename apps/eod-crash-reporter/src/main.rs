//! Out-of-process crash reporter helper for EOD Creation Kit (`PLAT-DELIV-01`).
//!
//! Reads a crash envelope + user consent JSON, scrubs PII, and emits a verified upload
//! payload only when the user has explicitly opted in.

use std::fs;
use std::path::PathBuf;

use eod_telemetry::{load_consent, prepare_crash_upload_payload, CrashReportEnvelope};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let report_path = opt_flag(&args, "--report").map(PathBuf::from);
    let consent_path = opt_flag(&args, "--consent").map(PathBuf::from);

    let (Some(report_path), Some(consent_path)) = (report_path, consent_path) else {
        println!(
            "{}",
            serde_json::json!({"ok": true, "mode": "standby", "usage": "--report <json> --consent <json>"})
        );
        return;
    };

    let consent = match load_consent(&consent_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("consent read error: {e}");
            std::process::exit(1);
        }
    };
    let raw = match fs::read_to_string(&report_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("report read error: {e}");
            std::process::exit(1);
        }
    };
    let env: CrashReportEnvelope = match serde_json::from_str(&raw) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("report parse error: {e}");
            std::process::exit(1);
        }
    };

    match prepare_crash_upload_payload(&consent, &env) {
        Ok(payload) => println!("{payload}"),
        Err(e) => {
            println!("{}", serde_json::json!({"ok": false, "skipped": true, "reason": e.to_string()}));
        }
    }
}

fn opt_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}
