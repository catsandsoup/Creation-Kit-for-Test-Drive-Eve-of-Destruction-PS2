//! Fast local BVH chunk cooker (`<2ms`) for live prop/shed collider patching (`EOD-LIVE-02`).
//!
//! Supports full 4x4 affine transforms (move, rotate, non-uniform scale, and skew/shear).

use eod_formats::{is_valid_affine_mat4, Mat4};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BvhCookError {
    #[error("invalid affine transform matrix (NaN, infinite, or singular)")]
    InvalidTransform,
    #[error("degenerate mesh: must contain at least 1 finite triangle")]
    DegenerateMesh,
    #[error("non-finite vertex coordinate in mesh")]
    NonFiniteVertex,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }

    pub fn expand_point(&mut self, p: [f32; 3]) {
        for i in 0..3 {
            if p[i] < self.min[i] {
                self.min[i] = p[i];
            }
            if p[i] > self.max[i] {
                self.max[i] = p[i];
            }
        }
    }

    pub fn union(a: Self, b: Self) -> Self {
        Self {
            min: [
                a.min[0].min(b.min[0]),
                a.min[1].min(b.min[1]),
                a.min[2].min(b.min[2]),
            ],
            max: [
                a.max[0].max(b.max[0]),
                a.max[1].max(b.max[1]),
                a.max[2].max(b.max[2]),
            ],
        }
    }

    pub fn longest_axis(&self) -> usize {
        let ex = self.max[0] - self.min[0];
        let ey = self.max[1] - self.min[1];
        let ez = self.max[2] - self.min[2];
        if ex >= ey && ex >= ez {
            0
        } else if ey >= ez {
            1
        } else {
            2
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BvhNode {
    pub bounds: Aabb,
    /// If `tri_count > 0`, leaf node starting at `first_or_left` in `triangles`.
    /// Otherwise interior node with children `first_or_left` and `first_or_left + 1`.
    pub first_or_left: u32,
    pub tri_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalBvhPatch {
    pub entity_id: u64,
    pub world_bounds: Aabb,
    pub nodes: Vec<BvhNode>,
    pub triangles: Vec<[[f32; 3]; 3]>,
}

/// Transforms a point through a column-major affine `Mat4` (including skew/shear).
pub fn transform_point(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

/// Generates a 12-triangle axis-aligned unit box `[-half, +half]` for instant prop/shed colliders.
pub fn box_triangles(half_extents: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
    let [hx, hy, hz] = half_extents;
    let v = [
        [-hx, -hy, -hz],
        [hx, -hy, -hz],
        [hx, hy, -hz],
        [-hx, hy, -hz],
        [-hx, -hy, hz],
        [hx, -hy, hz],
        [hx, hy, hz],
        [-hx, hy, hz],
    ];
    let idx: [[usize; 3]; 12] = [
        [0, 1, 2], [0, 2, 3], // -Z
        [4, 6, 5], [4, 7, 6], // +Z
        [0, 4, 5], [0, 5, 1], // -Y
        [3, 2, 6], [3, 6, 7], // +Y
        [0, 3, 7], [0, 7, 4], // -X
        [1, 5, 6], [1, 6, 2], // +X
    ];
    idx.iter().map(|t| [v[t[0]], v[t[1]], v[t[2]]]).collect()
}

/// Cooks a local world-space BVH patch for `entity_id` given local triangles + full affine `Mat4`.
pub fn cook_local_bvh_patch(
    entity_id: u64,
    local_tris: &[[[f32; 3]; 3]],
    transform: &Mat4,
) -> Result<LocalBvhPatch, BvhCookError> {
    if !is_valid_affine_mat4(transform) {
        return Err(BvhCookError::InvalidTransform);
    }
    if local_tris.is_empty() {
        return Err(BvhCookError::DegenerateMesh);
    }

    let mut world_tris = Vec::with_capacity(local_tris.len());
    let mut world_bounds = Aabb::empty();
    for tri in local_tris {
        let mut wt = [[0.0f32; 3]; 3];
        for (i, v) in tri.iter().enumerate() {
            if !v.iter().all(|c| c.is_finite()) {
                return Err(BvhCookError::NonFiniteVertex);
            }
            let p = transform_point(transform, *v);
            world_bounds.expand_point(p);
            wt[i] = p;
        }
        world_tris.push(wt);
    }

    let mut nodes = Vec::with_capacity(world_tris.len() * 2);
    nodes.push(BvhNode {
        bounds: world_bounds,
        first_or_left: 0,
        tri_count: world_tris.len() as u32,
    });
    subdivide(&mut nodes, &mut world_tris, 0);

    Ok(LocalBvhPatch {
        entity_id,
        world_bounds,
        nodes,
        triangles: world_tris,
    })
}

fn subdivide(nodes: &mut Vec<BvhNode>, tris: &mut [[[f32; 3]; 3]], node_idx: usize) {
    const MAX_LEAF_TRIS: u32 = 4;
    let first = nodes[node_idx].first_or_left as usize;
    let count = nodes[node_idx].tri_count as usize;
    if count <= MAX_LEAF_TRIS as usize {
        return;
    }

    let axis = nodes[node_idx].bounds.longest_axis();
    let slice = &mut tris[first..first + count];
    slice.sort_by(|a, b| {
        let ca = (a[0][axis] + a[1][axis] + a[2][axis]) / 3.0;
        let cb = (b[0][axis] + b[1][axis] + b[2][axis]) / 3.0;
        ca.total_cmp(&cb)
    });

    let mid = count / 2;
    let left_bounds = slice_bounds(&tris[first..first + mid]);
    let right_bounds = slice_bounds(&tris[first + mid..first + count]);

    let left_idx = nodes.len();
    nodes.push(BvhNode {
        bounds: left_bounds,
        first_or_left: first as u32,
        tri_count: mid as u32,
    });
    let right_idx = nodes.len();
    nodes.push(BvhNode {
        bounds: right_bounds,
        first_or_left: (first + mid) as u32,
        tri_count: (count - mid) as u32,
    });

    nodes[node_idx].first_or_left = left_idx as u32;
    nodes[node_idx].tri_count = 0;

    subdivide(nodes, tris, left_idx);
    subdivide(nodes, tris, right_idx);
}

fn slice_bounds(tris: &[[[f32; 3]; 3]]) -> Aabb {
    let mut b = Aabb::empty();
    for tri in tris {
        for v in tri {
            b.expand_point(*v);
        }
    }
    b
}
