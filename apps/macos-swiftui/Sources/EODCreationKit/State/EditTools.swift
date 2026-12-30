import Foundation
import Observation

/// What the mouse does on the picture in each editing mode, and with which settings.
/// ledger: WF2-TERRAIN-01
@MainActor
@Observable
final class EditTools {
    enum Ground: String, CaseIterable, Identifiable {
        case paint, raise, lower, smooth, flatten, ramp, hole, fill
        var id: String { rawValue }

        var title: String {
            switch self {
            case .paint: "Paint"
            case .raise: "Raise"
            case .lower: "Lower"
            case .smooth: "Smooth"
            case .flatten: "Flatten"
            case .ramp: "Ramp"
            case .hole: "Cut Hole"
            case .fill: "Close Hole"
            }
        }

        var image: String {
            switch self {
            case .paint: "paintbrush.pointed"
            case .raise: "arrow.up.to.line"
            case .lower: "arrow.down.to.line"
            case .smooth: "water.waves"
            case .flatten: "rectangle.compress.vertical"
            case .ramp: "triangle"
            case .hole: "circle.dashed"
            case .fill: "circle.fill"
            }
        }
    }

    enum Plants: String, CaseIterable, Identifiable {
        case paint, erase, drop
        var id: String { rawValue }

        var title: String {
            switch self {
            case .paint: "Paint"
            case .erase: "Erase"
            case .drop: "Drop to Ground"
            }
        }

        var image: String {
            switch self {
            case .paint: "leaf"
            case .erase: "eraser"
            case .drop: "arrow.down.to.line.compact"
            }
        }
    }

    enum RacePart: String, CaseIterable, Identifiable {
        case startLine = "start_line"
        case checkpoint
        case pitPoint = "pit_point"
        case obstacle
        var id: String { rawValue }

        var title: String {
            switch self {
            case .startLine: "Start Line"
            case .checkpoint: "Checkpoint"
            case .pitPoint: "Pit Point"
            case .obstacle: "Obstacle"
            }
        }

        var image: String {
            switch self {
            case .startLine: "flag.checkered"
            case .checkpoint: "flag"
            case .pitPoint: "parkingsign"
            case .obstacle: "exclamationmark.octagon"
            }
        }
    }

    enum NewLine: String { case decal, spline, mainRoute = "main_route", altRoute = "alt_route" }

    var ground = Ground.paint
    var paintBrush = "circle"
    var paintSize: Float = 8
    var paintOpacity: Float = 0.6
    var paintFalloff: Float = 0.5
    var smoothSize = 3
    var layer = 1
    var sculptSize: Float = 12
    var sculptFalloff: Float = 0.5
    /// Metres a second.
    var sculptSpeed: Float = 4
    var sculptStrength: Float = 0.6

    var plants = Plants.paint
    var plantKinds: [AssetSearchItem] = []
    var plantSize: Float = 10
    var plantDensity: Float = 3
    var plantSlope: Float = 35
    var plantMinScale: Float = 0.8
    var plantMaxScale: Float = 1.2

    var racePart: RacePart?
    var issues: [TrackIssue]?

    /// The line being edited, its chosen point, and the kind the next clicks draw.
    var path: PathRef?
    var point: Int?
    var starting: NewLine?
    var drawing = false
    var lineWidth: Float = 3
    var roadWidth: Float = 10
    var lineMaterial: String?

    var isDrawing: Bool { drawing || starting != nil }

    func forgetLine() {
        path = nil
        point = nil
        starting = nil
        drawing = false
        racePart = nil
    }

    /// The tool as the core understands it.
    func body(for mode: TrackEditMode) -> [String: any Sendable] {
        switch mode {
        case .terrainPaint: return groundTool
        case .foliagePaint: return plantTool
        case .navigation:
            if let racePart { return ["tool": "nav", "pick": racePart.rawValue] }
            return lineTool
        case .terrainDecals: return lineTool
        case .sceneEdit: return path == nil && !isDrawing ? ["tool": "none"] : lineTool
        }
    }

    private var groundTool: [String: any Sendable] {
        switch ground {
        case .paint:
            [
                "tool": "paint", "brush": paintBrush, "layer_index": layer, "radius_m": paintSize,
                "opacity": paintOpacity, "falloff": paintFalloff, "smooth_size": smoothSize
            ]
        case .hole, .fill:
            ["tool": "hole", "radius_m": sculptSize, "punch": ground == .hole]
        case .raise, .lower:
            ["tool": "sculpt", "sculpt": ground.rawValue, "radius_m": sculptSize, "strength": sculptSpeed, "falloff": sculptFalloff]
        case .smooth, .flatten, .ramp:
            ["tool": "sculpt", "sculpt": ground.rawValue, "radius_m": sculptSize, "strength": sculptStrength, "falloff": sculptFalloff]
        }
    }

    private var plantTool: [String: any Sendable] {
        switch plants {
        case .paint:
            [
                "tool": "plant", "asset_keys": plantKinds.map(\.key), "radius_m": plantSize, "density": plantDensity,
                "max_slope_deg": plantSlope, "min_scale": min(plantMinScale, plantMaxScale), "max_scale": max(plantMinScale, plantMaxScale)
            ]
        case .erase: ["tool": "unplant", "radius_m": plantSize]
        case .drop: ["tool": "drop_plants", "radius_m": plantSize]
        }
    }

    private var lineTool: [String: any Sendable] {
        var out: [String: any Sendable] = ["tool": "path", "drawing": drawing]
        if let path { out["path"] = path.body }
        guard let starting else { return out }
        var new: [String: any Sendable] = ["kind": starting.rawValue]
        switch starting {
        case .decal:
            new["name"] = "Decal"
            new["width_m"] = lineWidth
            if let lineMaterial { new["material_key"] = lineMaterial }
        case .spline:
            new["name"] = "Spline"
            new["width_m"] = roadWidth
            new["conformation"] = RoadShape.cutAndFill.rawValue
        case .mainRoute, .altRoute:
            break
        }
        out["start"] = new
        return out
    }

    /// The mouse wheel sets the size of the brush, or how much it plants. False when there is no brush.
    func turnWheel(_ clicks: Float, density: Bool, mode: TrackEditMode) -> Bool {
        let grow = powf(1.12, clicks)
        func resize(_ value: Float) -> Float { min(80, max(0.5, value * grow)) }
        switch mode {
        case .terrainPaint where density: return false
        case .terrainPaint where ground == .paint: paintSize = resize(paintSize)
        case .terrainPaint: sculptSize = resize(sculptSize)
        case .foliagePaint where density: plantDensity = min(20, max(0.1, plantDensity * grow))
        case .foliagePaint: plantSize = resize(plantSize)
        default: return false
        }
        return true
    }
}
