import CEodFfi
import Foundation

extension StudioClient {
    func setViewportTool(_ tool: ViewportTool) throws -> CommandOutcome {
        try callDispatch(["cmd": "set_viewport_tool", "tool": tool.rawValue])
    }

    func setGizmoSpace(_ space: GizmoSpace) throws -> CommandOutcome {
        try callDispatch(["cmd": "set_gizmo_space", "space": space.rawValue])
    }

    func toggleGizmoSpace() throws -> CommandOutcome {
        try callDispatch(["cmd": "toggle_gizmo_space"])
    }

    func setSnapping(
        enabled: Bool? = nil,
        moveStep: [Float]? = nil,
        rotateDeg: Float? = nil,
        scaleStep: [Float]? = nil,
        forgeSnap: Bool? = nil
    ) throws -> CommandOutcome {
        var body: [String: Any] = ["cmd": "set_snapping"]
        if let enabled { body["enabled"] = enabled }
        if let moveStep { body["move_step"] = moveStep }
        if let rotateDeg { body["rotate_deg"] = rotateDeg }
        if let scaleStep { body["scale_step"] = scaleStep }
        if let forgeSnap { body["forge_snap"] = forgeSnap }
        return try callDispatch(body)
    }

    func toggleSnapping() throws -> CommandOutcome {
        try callDispatch(["cmd": "toggle_snapping"])
    }

    func dropEntityToGround(
        entityId: UInt64,
        groundY: Float = 0.0,
        alignNormal: [Float]? = nil
    ) throws -> CommandOutcome {
        var body: [String: Any] = [
            "cmd": "drop_entity_to_ground",
            "entity_id": entityId,
            "ground_y": groundY
        ]
        if let alignNormal { body["align_normal"] = alignNormal }
        return try callDispatch(body)
    }

    func snapEntityToForgeSocket(
        entityId: UInt64,
        targetEntityId: UInt64,
        offsetLocal: [Float]
    ) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "snap_entity_to_forge_socket",
            "entity_id": entityId,
            "target_entity_id": targetEntityId,
            "offset_local": offsetLocal
        ])
    }

    func addRulerPoint(_ point: [Float]) throws -> CommandOutcome {
        try callDispatch(["cmd": "add_ruler_point", "point": point])
    }

    func clearRuler() throws -> CommandOutcome {
        try callDispatch(["cmd": "clear_ruler"])
    }

    func setViewportDisplay(
        selectionDisplay: SelectionDisplayMode? = nil,
        projection: ViewportProjection? = nil
    ) throws -> CommandOutcome {
        var body: [String: Any] = ["cmd": "set_viewport_display"]
        if let selectionDisplay { body["selection_display"] = selectionDisplay.rawValue }
        if let projection { body["projection"] = projection.rawValue }
        return try callDispatch(body)
    }

    /// Wait-free single-slot latest-pose push (<1 µs in Rust; never queues Tasks or blocks on TCP).
    nonisolated func pushFreecamPoseNow(pos: [Float], yaw: Float, pitch: Float) {
        let body: [String: Any] = [
            "op": "set_freecam_pose",
            "pos": pos,
            "yaw": yaw,
            "pitch": pitch
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: body) else { return }
        let jsonStr = String(decoding: data, as: UTF8.self)
        jsonStr.withCString { cstr in
            if let ptr = eod_studio_live_json(handle, cstr) {
                eod_string_free(ptr)
            }
        }
    }

    /// Synchronous read-only 3D overlay projection (<10 µs CPU) for 0-frame lockstep Metal rendering.
    nonisolated func buildOverlayFrameNow(
        camera: FreecamPose,
        selectedEntityId: UInt64?,
        aspect: Float
    ) -> OverlayFrame {
        var req: [String: Any] = [
            "camera": [
                "pos": camera.pos,
                "yaw": camera.yaw,
                "pitch": camera.pitch,
                "fov_deg": camera.fovDeg,
                "move_speed": camera.moveSpeed
            ],
            "aspect": aspect
        ]
        if let selectedEntityId {
            req["selected_entity_id"] = selectedEntityId
        }
        guard let data = try? JSONSerialization.data(withJSONObject: req) else { return .empty }
        let jsonStr = String(decoding: data, as: UTF8.self)
        let rawResp = jsonStr.withCString { cstr -> String in
            guard let ptr = eod_studio_overlay_json(handle, cstr) else { return "" }
            defer { eod_string_free(ptr) }
            return String(cString: ptr)
        }
        guard let respData = rawResp.data(using: .utf8),
              let env = try? JSONDecoder().decode(FfiEnvelope<OverlayFrame>.self, from: respData),
              env.ok, let frame = env.data else {
            return .empty
        }
        return frame
    }

    func liveSetFreecamPose(pos: [Float], yaw: Float, pitch: Float) throws {
        pushFreecamPoseNow(pos: pos, yaw: yaw, pitch: pitch)
    }

    func liveSendDriveInput(focused: Bool, vkKeys: [UInt8]) throws {
        let _: Bool = try callLiveGeneric([
            "op": "send_drive_input",
            "focused": focused,
            "vk_keys": vkKeys.map { Int($0) }
        ])
    }

    func liveFlushDeltas() throws -> DeltaSyncReport {
        try callLiveGeneric(["op": "flush_deltas"])
    }

    func liveResyncScene() throws -> DeltaSyncReport {
        try callLiveGeneric(["op": "resync_scene"])
    }

    func liveQueryRaceCars() throws -> [LiveCarState] {
        try callLiveGeneric(["op": "query_race_cars"])
    }

    func liveSetCarPose(slot: UInt32, pos: [Float], vel: [Float]? = nil, zeroVel: Bool = true) throws {
        var body: [String: Any] = [
            "op": "set_car_pose",
            "slot": Int(slot),
            "pos": pos,
            "zero_vel": zeroVel
        ]
        if let vel {
            body["vel"] = vel
            body["zero_vel"] = false
        }
        let _: Bool = try callLiveGeneric(body)
    }

    func liveInspectClick(x: Int, y: Int) throws {
        let body: [String: Any] = ["op": "inspect_click", "x": x, "y": y]
        guard let data = try? JSONSerialization.data(withJSONObject: body) else { return }
        let jsonStr = String(decoding: data, as: UTF8.self)
        jsonStr.withCString { cstr in
            if let ptr = eod_studio_live_json(handle, cstr) {
                eod_string_free(ptr)
            }
        }
    }

    func buildOverlayFrame(
        camera: FreecamPose,
        selectedEntityId: UInt64?,
        aspect: Float
    ) throws -> OverlayFrame {
        var req: [String: Any] = [
            "camera": [
                "pos": camera.pos,
                "yaw": camera.yaw,
                "pitch": camera.pitch,
                "fov_deg": camera.fovDeg,
                "move_speed": camera.moveSpeed
            ],
            "aspect": aspect
        ]
        if let selectedEntityId {
            req["selected_entity_id"] = selectedEntityId
        }
        let data = try JSONSerialization.data(withJSONObject: req)
        let jsonStr = String(decoding: data, as: UTF8.self)
        let rawResp = jsonStr.withCString { cstr -> String in
            guard let ptr = eod_studio_overlay_json(handle, cstr) else {
                return "{\"ok\":false,\"error\":\"null overlay response\"}"
            }
            defer { eod_string_free(ptr) }
            return String(cString: ptr)
        }
        return try decodeEnvelope(rawResp)
    }

    private func callLiveGeneric<T: Decodable & Sendable>(_ body: [String: Any]) throws -> T {
        let data = try JSONSerialization.data(withJSONObject: body)
        let jsonStr = String(decoding: data, as: UTF8.self)
        let rawResp = jsonStr.withCString { cstr -> String in
            guard let ptr = eod_studio_live_json(handle, cstr) else {
                return "{\"ok\":false,\"error\":\"null live response\"}"
            }
            defer { eod_string_free(ptr) }
            return String(cString: ptr)
        }
        return try decodeEnvelope(rawResp)
    }
}
