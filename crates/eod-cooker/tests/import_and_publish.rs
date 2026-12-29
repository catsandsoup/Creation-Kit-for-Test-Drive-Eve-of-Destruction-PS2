use eod_cooker::cook_local_bvh_patch;
use eod_formats::{
    parse_obj_mesh, read_and_verify_eodmod_ustar, sha256_hex, validate_workshop_submission,
    write_eodmod_ustar, EodModError, ModFileEntry, ModKind, ModManifest, ObjImportError,
    MAT4_IDENTITY, MOD_MANIFEST_SCHEMA,
};
use std::time::Instant;

#[test]
fn imported_obj_auto_bvh_under_50ms() {
    let obj = b"\
# Simple ramp wedge
v 0.0 0.0 0.0
v 4.0 0.0 0.0
v 4.0 0.0 6.0
v 0.0 0.0 6.0
v 4.0 2.0 6.0
v 0.0 2.0 6.0
f 1 2 3 4
f 1 2 5 6
";
    let t0 = Instant::now();
    let mesh = parse_obj_mesh(obj).expect("parse valid OBJ");
    let bvh = cook_local_bvh_patch(1, &mesh.triangles, &MAT4_IDENTITY).expect("cook auto-BVH");
    let ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert_eq!(mesh.triangles.len(), 4);
    assert!(!mesh.oversized_warning);
    assert_eq!(bvh.triangles.len(), 4);
    assert!(ms < 50.0, "OBJ import + auto-BVH took {ms:.2}ms");
}

#[test]
fn negative_import_rejects_corrupt_obj_without_panicking() {
    assert_eq!(parse_obj_mesh(b"v 1.0 2.0 3.0\n"), Err(ObjImportError::EmptyMesh));
    assert!(matches!(
        parse_obj_mesh(b"v NaN 0.0 0.0\nf 1 1 1\n"),
        Err(ObjImportError::MalformedVertex(1))
    ));
    assert!(matches!(
        parse_obj_mesh(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 99\n"),
        Err(ObjImportError::IndexOutOfBounds(4))
    ));
}

#[test]
fn eodmod_schema2_ustar_roundtrip_and_sha256_verify() {
    let dir = std::env::temp_dir().join(format!("eodmod_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out_path = dir.join("test_track.eodmod");

    let payload = br#"{"track":"custom"}"#.to_vec();
    let manifest = ModManifest {
        schema: MOD_MANIFEST_SCHEMA,
        id: "0123456789abcdef0123456789abcdef".into(),
        version: 1,
        kind: ModKind::Track,
        title: "Afton Sunset".into(),
        author: "Creator".into(),
        description: "Test custom track".into(),
        tags: vec!["track".into()],
        game_min: "1.0.0".into(),
        depends: vec![],
        retail_refs: vec!["a".repeat(64)],
        files: vec![ModFileEntry {
            path: "tracks/scene.json".into(),
            sha256: sha256_hex(&payload),
            size: payload.len() as u64,
        }],
        has_preview: false,
    };

    write_eodmod_ustar(&out_path, &manifest, &[("tracks/scene.json".into(), payload)], None)
        .expect("write USTAR .eodmod");
    let verified = read_and_verify_eodmod_ustar(&out_path).expect("verify USTAR .eodmod");
    assert_eq!(verified, manifest);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn negative_unauthenticated_workshop_upload_rejected() {
    let manifest = ModManifest {
        schema: MOD_MANIFEST_SCHEMA,
        id: "0123456789abcdef0123456789abcdef".into(),
        version: 1,
        kind: ModKind::Track,
        title: "Track".into(),
        author: "Creator".into(),
        description: String::new(),
        tags: vec![],
        game_min: String::new(),
        depends: vec![],
        retail_refs: vec![],
        files: vec![],
        has_preview: false,
    };
    assert_eq!(
        validate_workshop_submission(&manifest, None),
        Err(EodModError::UnauthenticatedWorkshopUpload)
    );
    assert_eq!(
        validate_workshop_submission(&manifest, Some("   ")),
        Err(EodModError::UnauthenticatedWorkshopUpload)
    );
}

#[test]
fn negative_bundled_retail_disc_asset_rejected_before_upload() {
    let manifest = ModManifest {
        schema: MOD_MANIFEST_SCHEMA,
        id: "0123456789abcdef0123456789abcdef".into(),
        version: 1,
        kind: ModKind::Track,
        title: "Illegal Bundle".into(),
        author: "Creator".into(),
        description: String::new(),
        tags: vec![],
        game_min: String::new(),
        depends: vec![],
        retail_refs: vec![],
        files: vec![ModFileEntry {
            path: "univ/TRK/AFTON.TRK".into(),
            sha256: "b".repeat(64),
            size: 1024,
        }],
        has_preview: false,
    };
    assert_eq!(
        validate_workshop_submission(&manifest, Some("gho_valid_token")),
        Err(EodModError::BundledRetailDiscAsset("univ/TRK/AFTON.TRK".into()))
    );
}
