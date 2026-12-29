//! ledger: EOD-RETAIL-01, WF2-IMPORT-01

use eod_formats::{import_obj_model, ModelAlpha, ModelFile};
use std::path::Path;

fn write(dir: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(dir.join(name), bytes).unwrap();
}

/// A red-over-blue picture on a wall that faces the viewer, as Blender writes it.
fn wall(dir: &Path) -> std::path::PathBuf {
    let mut picture = image::RgbaImage::new(2, 2);
    for (x, y, p) in picture.enumerate_pixels_mut() {
        *p = image::Rgba(if y == 0 { [255, 0, 0, 255] } else { [0, 0, 255, if x == 0 { 0 } else { 255 }] });
    }
    picture.save(dir.join("My Wall.png")).unwrap();
    write(dir, "wall.mtl", b"newmtl brick\nmap_Kd -s 1 1 1 C:\\art\\my wall.PNG\nnewmtl paint\nKd 0 1 0\n");
    write(
        dir,
        "wall.obj",
        b"mtllib wall.mtl\nv 2 5 1\nv 4 5 1\nv 4 7 1\nv 2 7 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
          usemtl brick\nf 1/1 2/2 3/3 4/4\nusemtl paint\nf -4 -3 -2\n",
    );
    dir.join("wall.obj")
}

#[test]
fn obj_keeps_its_pictures_and_faces_the_right_way() {
    let dir = tempfile::tempdir().unwrap();
    let got = import_obj_model(&wall(dir.path())).unwrap();
    assert_eq!(got.notes, Vec::<String>::new());
    assert_eq!(got.origin, [3.0, 5.0, -1.0], "the middle of the base, with z turned round");
    let (low, high) = got.model.bounds();
    assert_eq!((low, high), ([-1.0, 0.0, 0.0], [1.0, 2.0, 0.0]));
    let [brick, paint] = &got.model.parts[..] else { panic!("one part per material") };
    let picture = &got.model.textures[brick.texture.unwrap() as usize];
    assert_eq!((picture.width, picture.height, picture.alpha), (2, 2, ModelAlpha::Cutout));
    assert_eq!(got.model.textures[paint.texture.unwrap() as usize].rgba, [0, 255, 0, 255]);
    for v in &brick.vertices {
        assert_eq!(v.normal, [0.0, 0.0, -1.0], "it faced the viewer, who now looks along +z");
        let top = v.pos[1] > 1.0;
        assert_eq!(v.uv[1], if top { 0.0 } else { 1.0 }, "the picture's first row is at the top");
    }
}

#[test]
fn model_file_survives_a_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let model = import_obj_model(&wall(dir.path())).unwrap().model;
    let bytes = model.to_bytes();
    let back = ModelFile::from_bytes(&bytes).unwrap();
    assert_eq!(back.textures, model.textures);
    assert_eq!(back.to_bytes(), bytes);
}

#[test]
fn negative_damaged_model_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let good = import_obj_model(&wall(dir.path())).unwrap().model;
    let bytes = good.to_bytes();
    for cut in 0..bytes.len() {
        assert!(ModelFile::from_bytes(&bytes[..cut]).is_none(), "cut at {cut}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(ModelFile::from_bytes(&longer).is_none());
    let mut bad = good.clone();
    bad.parts[0].indices[0] = 99;
    assert!(ModelFile::from_bytes(&bad.to_bytes()).is_none(), "a corner that does not exist");
    let mut bad = good;
    bad.parts[0].vertices[0].pos[1] = f32::NAN;
    assert!(ModelFile::from_bytes(&bad.to_bytes()).is_none(), "a corner that is nowhere");
}

#[test]
fn negative_missing_pictures_are_reported_not_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let obj = wall(dir.path());
    std::fs::remove_file(dir.path().join("My Wall.png")).unwrap();
    let got = import_obj_model(&obj).unwrap();
    assert!(got.notes.iter().any(|n| n.contains("my wall.PNG")), "{:?}", got.notes);
    write(dir.path(), "My Wall.png", b"not a picture");
    let got = import_obj_model(&obj).unwrap();
    assert!(got.notes.iter().any(|n| n.contains("could not be read")), "{:?}", got.notes);
}
