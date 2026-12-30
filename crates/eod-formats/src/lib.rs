//! Pure-Rust parsers, writers, and retail asset indexers for EOD Creation Kit.

pub mod bundle;
pub mod curve;
pub mod decals;
pub mod eodmod;
pub mod foliage;
pub mod model_file;
pub mod model_picture;
pub mod navigation;
pub mod obj_import;
pub mod obj_model;
pub mod project;
pub mod splines;
pub mod retail_detect;
pub mod retail_index;
pub mod retail_mesh;
pub mod retail_query;
pub mod retail_template_scene;
pub mod retail_tex;
mod retail_vif;
pub mod rst0;
pub mod scene;
pub mod terrain;

pub use bundle::{
    create_project_bundle, load_project_bundle, move_bundle_to_trash, save_project_bundle,
    BundleError, BUNDLE_SUBDIRS, PROJECT_MANIFEST_FILENAME,
};
pub use curve::{lengths, right_of, smooth_curve};
pub use decals::{
    load_decal_container, save_decal_container, DecalContainerFile, DecalError, TerrainDecal,
    DECALS_FILENAME, DECALS_SCHEMA_VERSION,
};
pub use eodmod::{
    is_forbidden_retail_disc_file, is_mod_id, is_safe_content_path, is_sha256_hex,
    read_and_verify_eodmod_ustar, sha256_hex, validate_mod_manifest, validate_workshop_submission,
    write_eodmod_ustar, EodModError, ModFileEntry, ModKind, ModManifest, MOD_MANIFEST_SCHEMA,
};
pub use obj_import::{
    parse_obj_mesh, ImportedObjMesh, ObjImportError, OVERSIZED_TRI_WARNING_THRESHOLD,
};
pub use foliage::{
    load_foliage_painter, save_foliage_painter, FoliageError, FoliageInstance, FoliagePainterFile,
    FOLIAGE_FILENAME, FOLIAGE_SCHEMA_VERSION,
};
pub use retail_mesh::MeshVertex;
pub use model_file::{custom_model_file, custom_model_key, DiscModels, ModelAlpha, ModelFile, ModelPart, ModelTexture};
pub use obj_model::{import_obj_model, ObjModel};
pub use model_picture::{draw_archive_models, draw_model, picture_file, MODEL_PICTURE_SIZE};
pub use navigation::{
    load_navigation, save_navigation, NavObstacle, NavRoute, NavSplinePoint, NavigationError,
    NavigationFile, TrackCheckIssue, TrackCheckSeverity, NAV_FILENAME, NAV_SCHEMA_VERSION,
};
pub use splines::{
    load_splines, save_splines, GenericSpline, RoadConformationMode, SplineFile, SplineFileError,
    SPLINES_FILENAME, SPLINES_SCHEMA_VERSION,
};
pub use project::{
    slugify, track_id, EntityLayer, EodProjectFile, GameMode, InitialGroundPlanePreset,
    MenuPictures, ProjectSettings, TrackEntry, TrackOrigin, WeatherPreset,
    EODPROJ_SCHEMA_VERSION,
};
pub use retail_detect::{
    choose_game, chosen_game_file, default_kit_cache_dir, detect_retail_install, read_chosen_game,
    RetailInstallStatus,
};
pub use retail_index::{
    load_catalog_cache, save_catalog_cache, scan_universal_library, CatalogMaterialEntry,
    CatalogObjectEntry, CatalogTextureEntry, IndexError, RetailTrackTemplate, UniversalCatalog,
    CATALOG_FILENAME, CATALOG_VERSION,
};
pub use retail_query::{
    query_catalog, AssetQuery, AssetSearchItem, AssetSearchResult, AssetTab,
};
pub use retail_template_scene::populate_scene_from_retail_template;
pub use retail_tex::{decode_texture, downsample_rgba_box, png_bytes, write_png_thumbnail, DecodedTexture};
pub use rst0::{archive_crc32, Rst0Archive, Rst0Entry, Rst0Error};
pub use scene::{
    compose_affine_mat4, is_valid_affine_mat4, load_track_scene, save_track_scene, EntityKind,
    Mat4, RetailObjectRef, SceneEntity, SceneError, TrackSceneFile, MAT4_IDENTITY, SCENE_FILENAME,
    SCENE_SCHEMA_VERSION,
};
pub use terrain::{
    decode_eodtdlt1, default_wf2_terrain_layers, encode_eodtdlt1, load_terrain_delta,
    save_terrain_delta, TerrainDeltaFile, TerrainError, TerrainLayerDef, TerrainSurface,
    DEFAULT_TERRAIN_EXTENT_M, DEFAULT_TERRAIN_GRID_N, EODTDLT1_MAGIC, MAX_TERRAIN_GRID_N, SURFACE_AUTO,
    TERRAIN_DELTA_FILENAME, TERRAIN_LAYERS_FILENAME,
};
