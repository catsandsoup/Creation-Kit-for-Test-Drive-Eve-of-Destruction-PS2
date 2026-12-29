use eod_formats::{
    archive_crc32, decode_texture, detect_retail_install, load_catalog_cache, query_catalog,
    scan_universal_library, write_png_thumbnail, AssetQuery, AssetTab, Rst0Archive,
};
use tempfile::tempdir;

#[test]
fn synthetic_direct_rgba_tex_decodes_and_exports_png_thumbnail() {
    // 4x4 RGBA32 TEX blob: header (128 bytes) + 4*4*4 = 64 bytes
    let mut blob = vec![0u8; 128 + 64];
    blob[0..4].copy_from_slice(&4u32.to_le_bytes()); // width
    blob[4..8].copy_from_slice(&4u32.to_le_bytes()); // height
    blob[8..12].copy_from_slice(&1u32.to_le_bytes()); // levels
    blob[12..16].copy_from_slice(&3u32.to_le_bytes()); // format 3 = RGBA32
    blob[24..28].copy_from_slice(&0u32.to_le_bytes()); // pal = 0
    blob[28..32].copy_from_slice(&128u32.to_le_bytes()); // mip0 = 128
    for px in blob[128..].chunks_exact_mut(4) {
        px.copy_from_slice(&[200, 100, 50, 255]);
    }

    let decoded = decode_texture(&blob, true).expect("decode synthetic RGBA32 TEX");
    assert_eq!(decoded.width, 4);
    assert_eq!(decoded.height, 4);
    assert_eq!(decoded.alpha_kind, "opaque");
    assert_eq!(decoded.average_rgb, [200, 100, 50]);

    let tmp = tempdir().unwrap();
    let png_path = tmp.path().join("thumb.png");
    write_png_thumbnail(&decoded, 2, &png_path).expect("write PNG thumbnail");
    let png_bytes = std::fs::read(&png_path).unwrap();
    assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn synthetic_rst0_archive_parses_and_verifies_crc() {
    let payload = b"HELLO_EOD";
    let dir_off: u32 = 0x28;
    let payload_off: u32 = dir_off + 0x44;
    let mut buf = vec![0u8; payload_off as usize + payload.len()];
    buf[0..4].copy_from_slice(b"0TSR");
    buf[8..12].copy_from_slice(&6u32.to_le_bytes());
    buf[20..24].copy_from_slice(&dir_off.to_le_bytes());
    buf[24..28].copy_from_slice(&1u32.to_le_bytes());
    let hdr_crc = archive_crc32(&buf[..0x24]);
    buf[0x24..0x28].copy_from_slice(&hdr_crc.to_le_bytes());

    let d = dir_off as usize;
    buf[d..d + 8].copy_from_slice(b"test.txt");
    // FourCC stored reversed on disc: "TXET" -> "TEXT"
    buf[d + 0x20..d + 0x24].copy_from_slice(b"TXET");
    buf[d + 0x28..d + 0x2C].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    buf[d + 0x2C..d + 0x30].copy_from_slice(&0x44u32.to_le_bytes());
    let mem_crc = archive_crc32(payload);
    buf[d + 0x30..d + 0x34].copy_from_slice(&mem_crc.to_le_bytes());
    buf[payload_off as usize..].copy_from_slice(payload);

    let arc = Rst0Archive::from_bytes(buf, true).expect("parse synthetic RST0");
    assert_eq!(arc.version(), 6);
    let entry = arc.find("TEST.TXT").expect("case-insensitive find");
    assert_eq!(entry.fourcc, "TEXT");
    assert_eq!(arc.member_bytes(entry).unwrap(), payload);
}

#[test]
fn real_local_retail_disc_indexes_all_templates_models_skies_and_textures() {
    let status = detect_retail_install(None);
    let Some(disc_dir) = status.disc_dir else {
        // Gracefully skip on CI machines without a local retail disc.
        return;
    };
    if !status.disc_valid {
        return;
    }

    let tmp = tempdir().unwrap();
    let catalog = scan_universal_library(&disc_dir, Some(tmp.path())).expect("scan retail disc");
    assert!(catalog.archives_scanned >= 70, "expected >=70 retail archives");
    assert!(catalog.track_templates.len() >= 14, "expected all retail tracks");
    assert!(
        catalog.track_templates.iter().any(|t| t.stem == "HOMEBASE"),
        "HOMEBASE must be indexed as a template"
    );
    assert!(
        catalog.objects.iter().any(|o| o.category == "Skies & Environments"),
        "Permanent Invariant #1: skies must be indexed"
    );
    assert!(
        catalog.objects.iter().any(|o| o.category == "Vehicles & Wrecks"),
        "Permanent Invariant #1: retail cars must be indexed"
    );
    assert!(catalog.textures.len() > 100, "expected retail textures indexed");
    assert!(catalog.materials.len() > 100, "expected retail materials indexed");

    // Verify cache round-trip and search query API.
    let reloaded = load_catalog_cache(tmp.path()).expect("reload catalog cache");
    assert_eq!(reloaded.objects.len(), catalog.objects.len());

    let res = query_catalog(
        &reloaded,
        &AssetQuery {
            tab: Some(AssetTab::Objects),
            search: Some("sky".into()),
            category: None,
            limit: Some(10),
        },
    );
    assert!(res.matched_count > 0, "expected sky search hits");
}

#[test]
fn truncated_and_corrupt_rst0_tex_and_graf_return_errors_without_panicking() {
    assert!(Rst0Archive::from_bytes(vec![0, 1, 2], false).is_err());
    assert!(Rst0Archive::from_bytes(b"NOPE0000000000000000000000000000000000000000".to_vec(), false).is_err());
    assert!(decode_texture(&[0u8; 8], true).is_err());
    assert!(decode_texture(&[0xFFu8; 64], true).is_err());
    assert!(eod_formats::retail_mesh::decode_model_file(&[0u8; 16]).is_none());
    assert!(eod_formats::retail_mesh::parse_scene_graph(&[0u8; 4], false).is_none());
}

#[test]
fn chosen_game_is_remembered_until_it_disappears() {
    use eod_formats::{choose_game, read_chosen_game};
    let tmp = tempdir().unwrap();
    let (file, game) = (tmp.path().join("kit/game_path.txt"), tmp.path().join("eod"));
    assert!(choose_game(&file, Some(&game)).is_err(), "a missing game must be refused");
    assert_eq!(read_chosen_game(&file), None);

    std::fs::write(&game, b"game").unwrap();
    choose_game(&file, Some(&game)).unwrap();
    let own = tmp.path().canonicalize().unwrap().join("kit/game/eod");
    assert_eq!(read_chosen_game(&file), Some(own.clone()), "the game must not run from where it was built");
    assert_eq!(std::fs::read(&own).unwrap(), b"game");

    std::fs::write(&game, b"newer game").unwrap();
    choose_game(&file, Some(&game)).unwrap();
    assert_eq!(std::fs::read(&own).unwrap(), b"newer game");
    choose_game(&file, Some(&own)).unwrap();
    assert_eq!(std::fs::read(&own).unwrap(), b"newer game", "choosing the copy itself must not empty it");
    std::fs::remove_file(&own).unwrap();
    assert_eq!(read_chosen_game(&file), None, "a deleted game must not be started");

    choose_game(&file, None).unwrap();
    assert!(!file.exists());
}
