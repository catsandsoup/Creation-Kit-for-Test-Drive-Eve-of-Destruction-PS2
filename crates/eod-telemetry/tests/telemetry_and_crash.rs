//! Ring buffer, PII scrubbing, and opt-in k>=3 telemetry consent tests (`PLAT-DELIV-01`).

use eod_telemetry::{
    load_consent, prepare_crash_upload_payload, prepare_metric_payload, save_consent,
    CommandRingBuffer, CrashReportEnvelope, TelemetryConsent, TelemetryError,
    COMMAND_RING_CAPACITY,
};

#[test]
fn command_ring_buffer_caps_at_25_and_scrubs_pii_from_crash_reports() {
    let mut ring = CommandRingBuffer::default();
    for i in 0..40 {
        ring.push(format!("spawn_entity_{i}"), 1000 + i as u64);
    }
    let snap = ring.snapshot();
    assert_eq!(snap.len(), COMMAND_RING_CAPACITY);
    assert_eq!(snap[0].command_name, "spawn_entity_15");
    assert_eq!(snap[24].command_name, "spawn_entity_39");

    let env = CrashReportEnvelope::build(
        "1.0.0",
        "macos-aarch64",
        "panic at /Users/monty/secret/track.eodproj contact user@example.com",
        &ring,
    );
    assert!(!env.panic_summary.contains("/Users/monty"));
    assert!(!env.panic_summary.contains("user@example.com"));
    assert!(env.panic_summary.contains("<redacted_path>"));
    assert!(env.panic_summary.contains("<redacted_email>"));

    let tmp = tempfile::tempdir().unwrap();
    let cfg = tmp.path().join("consent.json");
    let opted_in = TelemetryConsent {
        crash_reports_enabled: true,
        usage_metrics_enabled: true,
        k_anonymity_min: 3,
    };
    save_consent(&cfg, &opted_in).unwrap();
    assert_eq!(load_consent(&cfg).unwrap(), opted_in);

    let crash_json = prepare_crash_upload_payload(&opted_in, &env).unwrap();
    assert!(crash_json.contains("spawn_entity_39"));
    let metric_json = prepare_metric_payload(&opted_in, "track_published", 5).unwrap();
    assert!(metric_json.contains("track_published"));
}

#[test]
fn negative_telemetry_blocks_upload_when_consent_disabled_or_k_below_3() {
    let default_consent = TelemetryConsent::default();
    assert!(!default_consent.crash_reports_enabled);
    assert!(!default_consent.usage_metrics_enabled);

    let ring = CommandRingBuffer::default();
    let env = CrashReportEnvelope::build("1.0.0", "macos-aarch64", "test", &ring);
    assert!(matches!(
        prepare_crash_upload_payload(&default_consent, &env),
        Err(TelemetryError::ConsentDisabled)
    ));
    assert!(matches!(
        prepare_metric_payload(&default_consent, "open_app", 10),
        Err(TelemetryError::ConsentDisabled)
    ));

    let opted_in = TelemetryConsent {
        crash_reports_enabled: true,
        usage_metrics_enabled: true,
        k_anonymity_min: 3,
    };
    assert!(matches!(
        prepare_metric_payload(&opted_in, "rare_event", 2),
        Err(TelemetryError::CohortBelowKAnonymity(2))
    ));
}
