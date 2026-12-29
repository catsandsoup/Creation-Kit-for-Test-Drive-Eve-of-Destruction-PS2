//! ledger: EOD-RETAIL-01

use eod_formats::retail_mesh::{DecodedModel, DecodedPart, MeshVertex};
use eod_formats::{
    detect_retail_install, draw_archive_models, draw_model, DecodedTexture, DiscModels, Rst0Archive,
    MODEL_PICTURE_SIZE,
};
use std::collections::HashMap;

/// An upright square, 2 m wide, facing the viewer at distance `z`.
fn square(texture: &str, z: f32, half: f32) -> DecodedPart {
    let corner = |x: f32, y: f32| MeshVertex {
        pos: [x * half, y * half, z],
        normal: [0.0, 0.0, 1.0],
        uv: [(x + 1.0) / 2.0, (1.0 - y) / 2.0],
    };
    DecodedPart {
        texture: texture.into(),
        vertices: vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    }
}

fn plain(rgb: [u8; 3]) -> DecodedTexture {
    DecodedTexture {
        width: 1,
        height: 1,
        levels: 1,
        format: 0,
        bits_per_pixel: 32,
        alpha_kind: "opaque".into(),
        average_rgb: rgb,
        rgba: vec![rgb[0], rgb[1], rgb[2], 255],
    }
}

fn middle(picture: &DecodedTexture) -> [u8; 4] {
    let at = ((picture.height / 2 * picture.width + picture.width / 2) * 4) as usize;
    picture.rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn model_picture_shows_the_textured_object_with_near_parts_in_front() {
    let textures = HashMap::from([("red".to_string(), plain([200, 0, 0])), ("blue".to_string(), plain([0, 0, 200]))]);
    for (near, far, red_in_front) in [("RED.tex", "blue", true), ("blue", "red", false)] {
        let model = DecodedModel { parts: vec![square(near, -0.1, 1.0), square(far, 0.1, 1.0)], ..Default::default() };
        let picture = draw_model(&model, &textures, 64).expect("a picture");
        let [r, _, b, a] = middle(&picture);
        assert_eq!(a, 255);
        assert_eq!(r > b, red_in_front, "the nearer square must hide the other, got r {r} b {b}");
        assert_eq!(picture.rgba[3], 0, "the background stays clear");
    }

    // Not mirrored: x runs to the right, or lettering would read backwards.
    let mut left = square("blue", 0.0, 1.0);
    left.vertices.iter_mut().for_each(|v| v.pos[0] -= 3.0);
    let model = DecodedModel { parts: vec![square("red", 0.0, 1.0), left], ..Default::default() };
    let picture = draw_model(&model, &textures, 64).expect("a picture");
    let red_columns = (0..64 * 64).filter(|i| picture.rgba[i * 4] > 100).map(|i| i % 64);
    assert!(red_columns.min().unwrap() > 32, "the object further along x belongs on the right");
}

#[test]
fn broken_or_empty_models_give_no_picture_and_never_panic() {
    assert!(draw_model(&DecodedModel::default(), &HashMap::new(), 64).is_none());
    let mut broken = square("missing", 0.0, 1.0);
    broken.vertices[1].pos[0] = f32::NAN;
    broken.vertices[0].uv = [f32::INFINITY, f32::NAN];
    broken.indices.extend([900, 901, 902]);
    let model = DecodedModel { parts: vec![broken], ..Default::default() };
    let picture = draw_model(&model, &HashMap::new(), 64).expect("the good triangle still shows");
    assert!(picture.rgba.chunks_exact(4).any(|p| p[3] == 255));
}

#[test]
fn real_track_objects_all_get_pictures() {
    let Some(disc) = detect_retail_install(None).disc_dir else { return };
    let archive = Rst0Archive::open(&disc.join("DATA/TRACKS/HOMEBASE.TRK"), false)

        .expect("Home Base archive");
    let out = tempfile::tempdir().unwrap();
    let start = std::time::Instant::now();
    let drawn = draw_archive_models(&archive, out.path()).expect("pictures");
    println!("{drawn} pictures in {:?}", start.elapsed());
    assert!(drawn > 300, "only {drawn} objects drawn");
    let png = std::fs::read(out.path().join("graf_0x196918.png")).expect("the deck's picture");
    assert_eq!(&png[16..20], &MODEL_PICTURE_SIZE.to_be_bytes());
}

#[test]
fn an_object_that_is_only_a_shadow_still_has_a_picture() {
    let mut faint = plain([0, 0, 0]);
    faint.rgba[3] = 30;
    faint.alpha_kind = "blend".into();
    let textures = HashMap::from([("shadow".to_string(), faint.clone()), ("afton-sh".to_string(), faint)]);
    for name in ["shadow.tex", "afton-sh.tex"] {
        let model = DecodedModel { parts: vec![square(name, 0.0, 1.0)], ..Default::default() };
        let picture = draw_model(&model, &textures, 64).expect("a picture");
        let [r, _, _, a] = middle(&picture);
        assert!(r > 40 && a > 150, "{name} is too faint to see: {:?}", middle(&picture));
    }
}

/// The disc stores road signs lying down and one digger on its roof.
#[test]
fn signs_and_the_digger_stand_the_right_way_up() {
    let Some(disc) = detect_retail_install(None).disc_dir else { return };
    let mut models = DiscModels::new(&disc);
    for key in ["univ/TRK/BAXTER/graf_0x424c8", "univ/TRK/ANOKA/graf_0xa5688", "univ/TRK/GILROY/graf_0x7ae88"] {
        let Some(sign) = models.read(key) else { continue };
        let (low, high) = sign.bounds();
        assert!(low[1].abs() < 1e-3, "{key} does not stand on its origin");
        assert!(high[1] > high[2] - low[2] || high[1] > 1.0, "{key} is lying down: {low:?} {high:?}");
    }
    let digger = models.read("univ/TRK/AFTON/graf_0x1bceb8").expect("the digger");
    let height = |tire: bool| {
        let parts = digger.parts.iter().filter(|p| {
            tire == p.texture.is_some_and(|t| digger.textures[t as usize].name.contains("tire"))
        });
        let ys: Vec<f32> = parts.flat_map(|p| &p.vertices).map(|v| v.pos[1]).collect();
        ys.iter().sum::<f32>() / ys.len() as f32
    };
    assert!(height(true) < height(false), "the digger's wheels are above its body");
}

#[test]
fn negative_library_keys_that_name_nothing_are_refused() {
    let Some(disc) = detect_retail_install(None).disc_dir else { return };
    let mut models = DiscModels::new(&disc);
    for key in ["", "univ", "univ/TRK/AFTON/graf_0xzz", "univ/TRK/AFTON/graf_0x1", "univ/TRK/../AFTON/a/b", "tex/TRK/AFTON/a.mod"] {
        assert!(models.read(key).is_none(), "{key}");
    }
    assert!(models.read("univ/RES/RACE/W_hayg1.mod").is_some(), "a model the game's own files lack");
}
