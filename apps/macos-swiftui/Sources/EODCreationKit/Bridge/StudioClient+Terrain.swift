import Foundation

extension StudioClient {
    func fillTerrainLayer(layerIndex: Int) throws -> CommandOutcome {
        try callDispatch(["cmd": "fill_terrain_layer", "layer_index": layerIndex])
    }

    func paintTerrainStroke(
        brush: String,
        layerIndex: Int,
        x: Float,
        z: Float,
        radiusM: Float,
        opacity: Float,
        falloff: Float,
        smoothSize: Int
    ) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "paint_terrain_stroke",
            "brush": brush,
            "layer_index": layerIndex,
            "x": x,
            "z": z,
            "radius_m": radiusM,
            "opacity": opacity,
            "falloff": falloff,
            "smooth_size": smoothSize
        ])
    }

    func sculptTerrainStroke(
        tool: String,
        x: Float,
        z: Float,
        radiusM: Float,
        strength: Float,
        falloff: Float
    ) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "sculpt_terrain_stroke",
            "tool": tool,
            "x": x,
            "z": z,
            "radius_m": radiusM,
            "strength": strength,
            "falloff": falloff
        ])
    }

    func setTerrainHole(x: Float, z: Float, radiusM: Float, punchHole: Bool) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "set_terrain_hole",
            "x": x,
            "z": z,
            "radius_m": radiusM,
            "punch_hole": punchHole
        ])
    }
}
