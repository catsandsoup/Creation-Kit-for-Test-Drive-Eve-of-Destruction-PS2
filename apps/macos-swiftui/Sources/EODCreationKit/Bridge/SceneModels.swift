import Foundation

enum TrackEditMode: String, CaseIterable, Codable, Sendable, Identifiable {
    case sceneEdit = "scene_edit"
    case terrainPaint = "terrain_paint"
    case terrainDecals = "terrain_decals"
    case foliagePaint = "foliage_paint"
    case navigation = "navigation"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .sceneEdit: "Scene Edit"
        case .terrainPaint: "Terrain Paint"
        case .terrainDecals: "Terrain Decals"
        case .foliagePaint: "Foliage Paint"
        case .navigation: "Navigation"
        }
    }

    var systemImage: String {
        switch self {
        case .sceneEdit: "cube"
        case .terrainPaint: "paintbrush.pointed"
        case .terrainDecals: "sparkles.rectangle.stack"
        case .foliagePaint: "tree"
        case .navigation: "point.topleft.down.to.point.bottomright.curvepath"
        }
    }
}

enum EntityKind: String, Codable, Sendable {
    case assetProp = "asset_prop"
    case invisibleTrackBarrier = "invisible_track_barrier"
    case invisibleHeightBarrier = "invisible_height_barrier"
    case group = "group"

    var label: String {
        switch self {
        case .assetProp: "Prop"
        case .invisibleTrackBarrier: "Track Barrier"
        case .invisibleHeightBarrier: "Height Barrier"
        case .group: "Group"
        }
    }

    var systemImage: String {
        switch self {
        case .assetProp: "cube.fill"
        case .invisibleTrackBarrier: "shield.lefthalf.filled"
        case .invisibleHeightBarrier: "arrow.up.to.line.compact"
        case .group: "folder.fill"
        }
    }
}

enum EntityLayer: String, CaseIterable, Codable, Sendable, Identifiable {
    case permanent
    case chaos

    var id: String { rawValue }

    var title: String {
        switch self {
        case .permanent: "Permanent"
        case .chaos: "Chaos"
        }
    }
}

struct SceneEntity: Decodable, Sendable, Identifiable, Equatable {
    let id: UInt64
    let name: String
    let kind: EntityKind
    let layer: EntityLayer
    let assetKey: String?
    let transform: [Float]
    let visible: Bool
    let frozen: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, kind, layer, transform, visible, frozen
        case assetKey = "asset_key"
    }
}

struct TerrainLayerDef: Decodable, Sendable, Equatable, Identifiable {
    let name: String
    let surface: String
    let tiling: [Float]
    let visible: Bool
    let textureKey: String?
    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name, surface, tiling, visible
        case textureKey = "texture_key"
    }
}

struct TerrainSummary: Decodable, Sendable, Equatable {
    let gridN: UInt32
    let extentM: Float
    let minHeight: Float
    let maxHeight: Float
    let paintedCells: Int
    let holeCount: Int
    let layers: [TerrainLayerDef]

    enum CodingKeys: String, CodingKey {
        case layers
        case gridN = "grid_n"
        case extentM = "extent_m"
        case minHeight = "min_height"
        case maxHeight = "max_height"
        case paintedCells = "painted_cells"
        case holeCount = "hole_count"
    }
}

struct ActiveSceneSnapshot: Decodable, Sendable, Equatable {
    let bundleDir: String
    let projectName: String
    let activeTrackId: String
    let mode: TrackEditMode
    let dirty: Bool
    let dirtyModes: [TrackEditMode]
    let canUndo: Bool
    let canRedo: Bool
    let permanentCount: Int
    let chaosCount: Int
    let entities: [SceneEntity]
    let viewport: ViewportToolState
    let terrain: TerrainSummary?
    let decalCount: Int?
    let foliageCount: Int?
    let navPointCount: Int?
    let navCheckpointCount: Int?
    let navHasPit: Bool?
    let splineCount: Int?
    let paths: [PathInfo]
    let nav: NavInfo

    enum CodingKeys: String, CodingKey {
        case mode, dirty, entities, viewport, terrain, paths, nav
        case decalCount = "decal_count"
        case foliageCount = "foliage_count"
        case navPointCount = "nav_point_count"
        case navCheckpointCount = "nav_checkpoint_count"
        case navHasPit = "nav_has_pit"
        case splineCount = "spline_count"
        case bundleDir = "bundle_dir"
        case projectName = "project_name"
        case activeTrackId = "active_track_id"
        case dirtyModes = "dirty_modes"
        case canUndo = "can_undo"
        case canRedo = "can_redo"
        case permanentCount = "permanent_count"
        case chaosCount = "chaos_count"
    }
}

struct SceneSnapshotPayload: Decodable, Sendable {
    let snapshot: ActiveSceneSnapshot
}

/// Pure-Swift column-major `mat4` affine compose/decompose matching `eod-formats::scene`.
struct AffineTRS: Sendable, Equatable {
    var posX: Float = 0
    var posY: Float = 0
    var posZ: Float = 0
    var rotX: Float = 0
    var rotY: Float = 0
    var rotZ: Float = 0
    var scaleX: Float = 1
    var scaleY: Float = 1
    var scaleZ: Float = 1
    var skewXY: Float = 0
    var skewXZ: Float = 0
    var skewYZ: Float = 0

    static func identityMat4() -> [Float] {
        [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    }

    func toMat4() -> [Float] {
        let rx = rotX * .pi / 180
        let ry = rotY * .pi / 180
        let rz = rotZ * .pi / 180
        let (sx, cx) = (sin(rx), cos(rx))
        let (sy, cy) = (sin(ry), cos(ry))
        let (sz, cz) = (sin(rz), cos(rz))

        let r00 = cy * cz, r01 = cy * sz, r02 = -sy
        let r10 = sx * sy * cz - cx * sz, r11 = sx * sy * sz + cx * cz, r12 = sx * cy
        let r20 = cx * sy * cz + sx * sz, r21 = cx * sy * sz - sx * cz, r22 = cx * cy

        let sh0 = (scaleX, Float(0), Float(0))
        let sh1 = (skewXY * scaleY, scaleY, Float(0))
        let sh2 = (skewXZ * scaleZ, skewYZ * scaleZ, scaleZ)

        func mul(_ v: (Float, Float, Float)) -> (Float, Float, Float) {
            (
                r00 * v.0 + r10 * v.1 + r20 * v.2,
                r01 * v.0 + r11 * v.1 + r21 * v.2,
                r02 * v.0 + r12 * v.1 + r22 * v.2
            )
        }
        let c0 = mul(sh0), c1 = mul(sh1), c2 = mul(sh2)
        return [
            c0.0, c0.1, c0.2, 0,
            c1.0, c1.1, c1.2, 0,
            c2.0, c2.1, c2.2, 0,
            posX, posY, posZ, 1
        ]
    }

    static func fromMat4(_ m: [Float]) -> AffineTRS {
        guard m.count == 16 else { return AffineTRS() }
        var out = AffineTRS()
        out.posX = m[12]
        out.posY = m[13]
        out.posZ = m[14]

        // QR-style extraction of scale, skew, and rotation from columns c0, c1, c2.
        let c0 = (m[0], m[1], m[2])
        let c1 = (m[4], m[5], m[6])
        let c2 = (m[8], m[9], m[10])

        func len(_ v: (Float, Float, Float)) -> Float { sqrt(v.0 * v.0 + v.1 * v.1 + v.2 * v.2) }
        func dot(_ a: (Float, Float, Float), _ b: (Float, Float, Float)) -> Float {
            a.0 * b.0 + a.1 * b.1 + a.2 * b.2
        }

        let sx = max(len(c0), 1e-4)
        let u0 = (c0.0 / sx, c0.1 / sx, c0.2 / sx)
        let d01 = dot(u0, c1)
        let o1 = (c1.0 - d01 * u0.0, c1.1 - d01 * u0.1, c1.2 - d01 * u0.2)
        let sy = max(len(o1), 1e-4)
        let u1 = (o1.0 / sy, o1.1 / sy, o1.2 / sy)
        let d02 = dot(u0, c2)
        let d12 = dot(u1, c2)
        let o2 = (
            c2.0 - d02 * u0.0 - d12 * u1.0,
            c2.1 - d02 * u0.1 - d12 * u1.1,
            c2.2 - d02 * u0.2 - d12 * u1.2
        )
        let sz = max(len(o2), 1e-4)
        let u2 = (o2.0 / sz, o2.1 / sz, o2.2 / sz)

        out.scaleX = sx
        out.scaleY = sy
        out.scaleZ = sz
        out.skewXY = d01 / sy
        out.skewXZ = d02 / sz
        out.skewYZ = d12 / sz

        let clamped = max(-1, min(1, -u0.2))
        out.rotY = asin(clamped) * 180 / .pi
        out.rotX = atan2(u1.2, u2.2) * 180 / .pi
        out.rotZ = atan2(u0.1, u0.0) * 180 / .pi
        return out
    }
}
