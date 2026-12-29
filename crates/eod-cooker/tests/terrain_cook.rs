use eod_cooker::{
    apply_paint_stroke, apply_sculpt_stroke, apply_terrain_hole_brush, fill_terrain_layer,
    TerrainCookError, TerrainPaintBrush, TerrainSculptTool,
};
use eod_formats::{decode_eodtdlt1, encode_eodtdlt1, TerrainDeltaFile, TerrainError};
use std::time::Instant;

#[test]
fn terrain_paint_sculpt_holes_and_eodtdlt1_roundtrip_under_150ms() {
    let mut terrain = TerrainDeltaFile::empty(128, 500.0);

    let t0 = Instant::now();
    // Fill with Grass (layer 4), paint Sand verge (layer 1), Gravel road (layer 2), Smooth transition.
    fill_terrain_layer(&mut terrain, 4).unwrap();
    let s1 = apply_paint_stroke(&mut terrain, TerrainPaintBrush::Circle, 1, 0.0, 0.0, 30.0, 1.0, 0.5, 5).unwrap();
    assert!(s1.modified_cells > 0);
    let s2 = apply_paint_stroke(&mut terrain, TerrainPaintBrush::Bitmap, 2, 10.0, 0.0, 20.0, 1.0, 0.2, 5).unwrap();
    assert!(s2.modified_cells > 0);
    apply_paint_stroke(&mut terrain, TerrainPaintBrush::Smooth, 2, 10.0, 0.0, 20.0, 1.0, 0.5, 2).unwrap();

    // Sculpt Raise, Lower, Flatten, Smooth, Ramp.
    let sc = apply_sculpt_stroke(&mut terrain, TerrainSculptTool::Raise, 0.0, 0.0, 25.0, 4.0, 0.5, None, None).unwrap();
    assert!(sc.modified_vertices > 0);
    apply_sculpt_stroke(&mut terrain, TerrainSculptTool::Ramp, 30.0, 0.0, 25.0, 3.0, 0.2, Some(0.0), Some([50.0, 6.0, 0.0])).unwrap();

    // Punch 1-bit tunnel portal holes.
    let h = apply_terrain_hole_brush(&mut terrain, -40.0, 20.0, 15.0, true).unwrap();
    assert!(h.modified_cells > 0);
    assert!(terrain.hole_count() > 0);

    // Encode & decode EODTDLT1 losslessly (including 1-bit hole mask).
    let bin = encode_eodtdlt1(&terrain).unwrap();
    let decoded = decode_eodtdlt1(&bin).unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f32() * 1000.0;

    assert_eq!(decoded.grid_n, 128);
    assert_eq!(decoded.height_delta, terrain.height_delta);
    assert_eq!(decoded.surface_override, terrain.surface_override);
    assert_eq!(decoded.hole_mask, terrain.hole_mask);
    assert!(elapsed_ms < 150.0, "terrain cook + EODTDLT1 roundtrip took {elapsed_ms:.1}ms");
}

#[test]
fn negative_terrain_rejects_corrupt_eodtdlt1_and_invalid_brush_params() {
    assert_eq!(decode_eodtdlt1(&[0u8; 4]), Err(TerrainError::Truncated(4)));

    let mut bad_magic = vec![0u8; 64];
    bad_magic[0..8].copy_from_slice(b"BADMAGIC");
    assert_eq!(decode_eodtdlt1(&bad_magic), Err(TerrainError::BadMagic));

    let mut terrain = TerrainDeltaFile::empty(32, 200.0);
    assert!(matches!(
        apply_paint_stroke(&mut terrain, TerrainPaintBrush::Circle, 99, 0.0, 0.0, 10.0, 1.0, 0.5, 5),
        Err(TerrainCookError::LayerOutOfBounds(99))
    ));
    assert!(matches!(
        apply_sculpt_stroke(&mut terrain, TerrainSculptTool::Raise, f32::NAN, 0.0, 10.0, 1.0, 0.5, None, None),
        Err(TerrainCookError::InvalidParam(_))
    ));
    assert!(matches!(
        apply_terrain_hole_brush(&mut terrain, 0.0, 0.0, -5.0, true),
        Err(TerrainCookError::InvalidParam(_))
    ));
}
