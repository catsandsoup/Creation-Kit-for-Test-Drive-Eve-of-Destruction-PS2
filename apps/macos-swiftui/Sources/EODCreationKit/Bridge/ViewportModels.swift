import Foundation

enum ViewportTool: String, CaseIterable, Codable, Sendable, Identifiable {
    case select
    case move
    case rotate
    case scale
    case skew
    case ruler

    var id: String { rawValue }

    var title: String {
        switch self {
        case .select: "Select"
        case .move: "Move"
        case .rotate: "Rotate"
        case .scale: "Scale"
        case .skew: "Skew"
        case .ruler: "Ruler"
        }
    }

    var shortcutHint: String {
        switch self {
        case .select: "Q"
        case .move: "W"
        case .rotate: "E"
        case .scale: "R"
        case .skew: "⇧R"
        case .ruler: "M"
        }
    }

    var systemImage: String {
        switch self {
        case .select: "cursorarrow"
        case .move: "arrow.up.and.down.and.arrow.left.and.right"
        case .rotate: "arrow.trianglehead.2.clockwise.rotate.90"
        case .scale: "arrow.up.left.and.arrow.down.right"
        case .skew: "skew"
        case .ruler: "ruler"
        }
    }
}

enum GizmoSpace: String, CaseIterable, Codable, Sendable, Identifiable {
    case world
    case local

    var id: String { rawValue }

    var title: String {
        switch self {
        case .world: "World"
        case .local: "Local"
        }
    }

    var systemImage: String {
        switch self {
        case .world: "globe"
        case .local: "cube.transparent"
        }
    }
}

enum SelectionDisplayMode: String, CaseIterable, Codable, Sendable, Identifiable {
    case full
    case none

    var id: String { rawValue }
    var title: String { self == .full ? "Full" : "None" }
}

enum ViewportProjection: String, CaseIterable, Codable, Sendable, Identifiable {
    case perspective
    case orthographic

    var id: String { rawValue }
    var title: String { self == .perspective ? "Perspective" : "Orthographic" }
}

struct SnappingSettings: Codable, Sendable, Equatable {
    var enabled: Bool = false
    var moveStep: [Float] = [1.0, 1.0, 1.0]
    var rotateDeg: Float = 15.0
    var scaleStep: [Float] = [1.0, 1.0, 1.0]
    var forgeSnap: Bool = true
    var forgeSnapRadiusM: Float = 1.5

    enum CodingKeys: String, CodingKey {
        case enabled
        case moveStep = "move_step"
        case rotateDeg = "rotate_deg"
        case scaleStep = "scale_step"
        case forgeSnap = "forge_snap"
        case forgeSnapRadiusM = "forge_snap_radius_m"
    }
}

struct RulerState: Codable, Sendable, Equatable {
    var points: [[Float]] = []
}

struct ViewportToolState: Codable, Sendable, Equatable {
    var tool: ViewportTool = .select
    var gizmoSpace: GizmoSpace = .world
    var snapping: SnappingSettings = SnappingSettings()
    var selectionDisplay: SelectionDisplayMode = .full
    var projection: ViewportProjection = .perspective
    var ruler: RulerState = RulerState()

    enum CodingKeys: String, CodingKey {
        case tool, snapping, projection, ruler
        case gizmoSpace = "gizmo_space"
        case selectionDisplay = "selection_display"
    }
}

struct FreecamPose: Codable, Sendable, Equatable {
    var pos: [Float] = [0, 12, -24]
    var yaw: Float = 0
    var pitch: Float = -0.25
    var fovDeg: Float = 60
    var moveSpeed: Float = 24

    enum CodingKeys: String, CodingKey {
        case pos, yaw, pitch
        case fovDeg = "fov_deg"
        case moveSpeed = "move_speed"
    }

    /// Basis vectors `(right, up, forward)` matching `eod-viewport::FreecamPose` & `eod-recomp`.
    func basis() -> ((Float, Float, Float), (Float, Float, Float), (Float, Float, Float)) {
        let sy = sin(yaw), cy = cos(yaw)
        let clamped = max(-1.45, min(1.45, pitch))
        let sp = sin(clamped), cp = cos(clamped)
        let right = (cy, Float(0), -sy)
        let up = (-sy * sp, cp, -cy * sp)
        let fwd = (sy * cp, sp, cy * cp)
        return (right, up, fwd)
    }

    mutating func applyFly(forward: Float, right: Float, up: Float, dt: Float, boost: Bool) {
        guard dt > 0 else { return }
        let (r, _, f) = basis()
        let speed = moveSpeed * (boost ? 3.0 : 1.0) * dt
        pos[0] += (f.0 * forward + r.0 * right) * speed
        pos[1] += (f.1 * forward + up) * speed
        pos[2] += (f.2 * forward + r.2 * right) * speed
    }

    mutating func applyLook(dyaw: Float, dpitch: Float) {
        yaw += dyaw
        pitch = max(-1.45, min(1.45, pitch + dpitch))
    }

    mutating func applyOrbit(pivot: [Float], dyaw: Float, dpitch: Float) {
        // The pivot keeps its place in the picture, wherever that is, so nothing jumps.
        let arm = (pos[0] - pivot[0], pos[1] - pivot[1], pos[2] - pivot[2])
        func along(_ b: (Float, Float, Float)) -> Float { arm.0 * b.0 + arm.1 * b.1 + arm.2 * b.2 }
        let old = basis()
        let (x, y, z) = (along(old.0), along(old.1), along(old.2))
        applyLook(dyaw: dyaw, dpitch: dpitch)
        let (r, u, f) = basis()
        pos = [
            pivot[0] + r.0 * x + u.0 * y + f.0 * z,
            pivot[1] + r.1 * x + u.1 * y + f.1 * z,
            pivot[2] + r.2 * x + u.2 * y + f.2 * z
        ]
    }

    mutating func applyPan(dx: Float, dy: Float) {
        let (r, u, _) = basis()
        pos[0] += r.0 * dx + u.0 * dy
        pos[1] += r.1 * dx + u.1 * dy
        pos[2] += r.2 * dx + u.2 * dy
    }

    mutating func applyDolly(_ delta: Float) {
        let (_, _, f) = basis()
        pos[0] += f.0 * delta
        pos[1] += f.1 * delta
        pos[2] += f.2 * delta
    }

    /// Raycasts normalized screen coordinates (`u, v in [0, 1]`, top-left origin) onto `y = groundY`,
    /// falling back to 20 m ahead along the cursor ray when pointing at the sky (WF2 rule).
    func raycastCursorPlacement(u: Float, v: Float, aspect: Float, groundY: Float = 0.0) -> [Float] {
        let ndcX = u * 2.0 - 1.0
        let ndcY = 1.0 - v * 2.0
        let tanHalf = tan(fovDeg * .pi / 360.0)
        let (r, up, f) = basis()
        let rawX = f.0 + r.0 * (ndcX * tanHalf * aspect) + up.0 * (ndcY * tanHalf)
        let rawY = f.1 + r.1 * (ndcX * tanHalf * aspect) + up.1 * (ndcY * tanHalf)
        let rawZ = f.2 + r.2 * (ndcX * tanHalf * aspect) + up.2 * (ndcY * tanHalf)
        let len = max(1e-5, sqrt(rawX * rawX + rawY * rawY + rawZ * rawZ))
        let dx = rawX / len, dy = rawY / len, dz = rawZ / len
        if abs(dy) > 1e-4 {
            let t = (groundY - pos[1]) / dy
            if t > 0.5 && t <= 180.0 {
                return [pos[0] + dx * t, groundY, pos[2] + dz * t]
            }
        }
        return [pos[0] + dx * 20.0, pos[1] + dy * 20.0, pos[2] + dz * 20.0]
    }
}

struct OverlayLine: Decodable, Sendable, Equatable {
    let x0: Float
    let y0: Float
    let x1: Float
    let y1: Float
    let color: [Float]
}

struct OverlayLabel: Decodable, Sendable, Equatable, Identifiable {
    let u: Float
    let v: Float
    let text: String
    let color: [Float]
    var id: String { "\(text)_\(Int(u * 1000))_\(Int(v * 1000))" }
}

struct OverlayFrame: Decodable, Sendable, Equatable {
    let lines: [OverlayLine]
    let labels: [OverlayLabel]
    let gizmoDisabled: Bool
    let forgeSnapTargetId: UInt64?

    static let empty = OverlayFrame(lines: [], labels: [], gizmoDisabled: false, forgeSnapTargetId: nil)

    enum CodingKeys: String, CodingKey {
        case lines, labels
        case gizmoDisabled = "gizmo_disabled"
        case forgeSnapTargetId = "forge_snap_target_id"
    }
}
