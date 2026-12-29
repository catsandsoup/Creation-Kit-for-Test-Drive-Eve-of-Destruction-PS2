//! Multithreaded geometry, road spline, terrain, BVH, and foliage cooker.

pub mod bvh_patch;
pub mod decal_cooker;
pub mod foliage_scatter;
pub mod nav_cooker;
pub mod spline_cooker;
pub mod terrain_brush;

pub use bvh_patch::{
    box_triangles, cook_local_bvh_patch, transform_point, Aabb, BvhCookError, BvhNode,
    LocalBvhPatch,
};
pub use decal_cooker::{cook_decal_container, cook_decal_strip_mesh, CookedDecalMesh, DecalCookError};
pub use foliage_scatter::{scatter_foliage_stroke, FoliageCookError};
pub use nav_cooker::{build_nav_sectors, run_track_check, NavCookError, NavSector};
pub use spline_cooker::{
    bend_mesh_along_spline, cook_road_conformation, place_objects_along_spline, RoadCookOutput,
    SplineCookError,
};
pub use terrain_brush::{
    apply_paint_stroke, apply_sculpt_stroke, apply_terrain_hole_brush, fill_terrain_layer,
    TerrainCookError, TerrainPaintBrush, TerrainPatchStats, TerrainSculptTool,
};
