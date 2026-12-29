//! Ed25519 signed update manifest, 10s crash rollback, allowlist, and sealed bundle
//! zero-external-dev-tool dependency tests (`PLAT-DELIV-01`).

use std::path::Path;
use std::process::Command;

use eod_updater::{
    audit_macho_otool_lines, begin_update_trial, check_rollback_needed, generate_ed25519_keypair,
    mark_startup_healthy, sign_release_manifest, validate_allowed_external_url,
    verify_release_manifest, ReleaseManifest, UpdaterError,
};

#[test]
fn ed25519_signed_manifest_verifies_and_10s_rollback_guard_recovers() {
    let (pkcs8, pubkey) = generate_ed25519_keypair().unwrap();
    let manifest = ReleaseManifest {
        version: "1.0.1".into(),
        download_url: "https://github.com/catsandsoup/Creation-Kit-for-Test-Drive-Eve-of-Destruction-PS2/releases/download/v1.0.1/EODCreationKit.dmg".into(),
        sha256_hex: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
        release_notes: "Initial v1.0.1".into(),
    };
    let signed = sign_release_manifest(manifest, &pkcs8).unwrap();
    verify_release_manifest(&signed, &pubkey).unwrap();

    // 10-second crash rollback guard
    let tmp = tempfile::tempdir().unwrap();
    begin_update_trial(tmp.path(), "1.0.0", "1.0.1", 1000).unwrap();
    // Simulate crash at t=1004 (inside 10s window, healthy=false) -> rollback to 1.0.0
    let rb = check_rollback_needed(tmp.path(), 1004).unwrap();
    assert_eq!(rb.as_deref(), Some("1.0.0"));

    // Once candidate survives startup and confirms healthy -> no rollback needed
    mark_startup_healthy(tmp.path()).unwrap();
    assert_eq!(check_rollback_needed(tmp.path(), 1020).unwrap(), None);
}

#[test]
fn negative_sealed_app_has_zero_external_dev_tool_dependencies() {
    // 1. Tampered Ed25519 signature rejected cleanly
    let (pkcs8, pubkey) = generate_ed25519_keypair().unwrap();
    let manifest = ReleaseManifest {
        version: "1.0.1".into(),
        download_url: "https://github.com/catsandsoup/eod/releases/download/v1/app.dmg".into(),
        sha256_hex: "deadbeef".into(),
        release_notes: "Test".into(),
    };
    let mut signed = sign_release_manifest(manifest, &pkcs8).unwrap();
    signed.manifest.version = "9.9.9-tampered".into();
    assert!(matches!(
        verify_release_manifest(&signed, &pubkey),
        Err(UpdaterError::Signature(_))
    ));

    // 2. Disallowed external URL rejected cleanly
    assert!(matches!(
        validate_allowed_external_url("https://evil.example.com/payload.dmg"),
        Err(UpdaterError::DisallowedHost(_))
    ));

    // 3. Mach-O audit rejects Homebrew / Python / dev toolchain links and accepts sealed @rpath + system libs
    let bad_otool = "EODCreationKit:\n\t/opt/homebrew/lib/libpython3.12.dylib (compatibility version 3.12.0)\n";
    assert!(matches!(
        audit_macho_otool_lines(bad_otool),
        Err(UpdaterError::ForbiddenExternalDependency(_))
    ));

    let good_otool = "EODCreationKit:\n\t@rpath/libeod_ffi.dylib (compatibility version 0.0.0)\n\t/System/Library/Frameworks/Metal.framework/Versions/A/Metal (compatibility version 1.0.0)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0)\n";
    audit_macho_otool_lines(good_otool).unwrap();

    // 4. If a sealed macOS .app bundle is already built in target/macos, audit its real Mach-O binary too
    let app_bin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/macos/EOD Creation Kit.app/Contents/MacOS/EODCreationKit");
    if app_bin.exists() {
        let out = Command::new("otool").args(["-L"]).arg(&app_bin).output().unwrap();
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        audit_macho_otool_lines(&text).expect("sealed macOS .app must have zero external dev tool dependencies");
    }
}
