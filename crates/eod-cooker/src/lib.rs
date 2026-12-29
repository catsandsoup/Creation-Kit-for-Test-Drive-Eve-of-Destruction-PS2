//! Multithreaded geometry, road spline, terrain, BVH, and foliage cooker.

pub mod bvh_patch;
pub mod terrain_brush;

pub use bvh_patch::{
    box_triangles, cook_local_bvh_patch, transform_point, Aabb, BvhCookError, BvhNode,
    LocalBvhPatch,
};
pub use terrain_brush::{
    apply_paint_stroke, apply_sculpt_stroke, apply_terrain_hole_brush, fill_terrain_layer,
    TerrainCookError, TerrainPaintBrush, TerrainPatchStats, TerrainSculptTool,
};
