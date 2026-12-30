import Foundation

/// Lines, brushes and race parts: what the panels and the picture do with them.
extension StudioAppModel {
    /// Changes whenever the mouse has to do something else.
    var toolKey: String {
        guard let scene = activeScene,
              let data = try? JSONSerialization.data(withJSONObject: tools.body(for: scene.mode), options: .sortedKeys) else { return "" }
        return String(decoding: data, as: UTF8.self)
    }

    func applyTool() {
        guard let scene = activeScene else { return }
        pointer.send(.use(tools.body(for: scene.mode)))
    }

    var chosenPath: PathInfo? {
        guard let path = tools.path else { return nil }
        return activeScene?.paths.first { $0.path == path }
    }

    func paths(_ kinds: PathRef.Kind...) -> [PathInfo] {
        activeScene?.paths.filter { kinds.contains($0.path.kind) } ?? []
    }

    /// Runs one command and shows what it said.
    func edit(_ body: [String: any Sendable]) async {
        do {
            let outcome = try await client.callDispatch(body)
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    // MARK: Lines

    func startLine(_ kind: EditTools.NewLine) {
        guard liveStatus?.connected == true else {
            errorBanner = "Start the game first. Lines are drawn on the running track."
            return
        }
        tools.forgetLine()
        if kind == .spline { selectedEntityId = nil }
        tools.starting = kind
        inspectorPresented = true
        InteractiveMetalView.takeKeys()
    }

    func choosePath(_ path: PathRef?) {
        tools.forgetLine()
        if path != nil { selectedEntityId = nil }
        tools.path = path
        InteractiveMetalView.takeKeys()
    }

    func finishDrawing() {
        tools.starting = nil
        tools.drawing = false
        tools.racePart = nil
    }

    func editPath(_ path: PathRef, _ change: [String: any Sendable]) async {
        await edit(["cmd": "edit_path", "path": path.body, "change": change])
    }

    func deletePath(_ path: PathRef) async {
        await edit(["cmd": "delete_path", "path": path.body])
    }

    /// Delete takes the chosen point first, then the whole line. False when no line is being edited.
    func deleteFromLine() async -> Bool {
        guard tools.racePart == nil, let path = tools.path else { return false }
        if tools.point != nil {
            pointer.send(.deletePoint)
        } else {
            await deletePath(path)
        }
        return true
    }

    /// Escape ends drawing, then lets go of the line. False when there was nothing to end.
    func escapeLine() -> Bool {
        if tools.isDrawing || tools.racePart != nil {
            finishDrawing()
        } else if tools.path != nil {
            tools.forgetLine()
        } else {
            return false
        }
        return true
    }

    func setMaterial(_ item: AssetSearchItem) async {
        guard item.key.hasPrefix("tex/") else {
            errorBanner = "\(item.name) is not a picture. Choose one from Textures or Decals."
            return
        }
        guard let info = chosenPath else {
            tools.lineMaterial = item.key
            showStatusToast("New markings use \(item.name)")
            return
        }
        switch info.path.kind {
        case .decal:
            await edit(["cmd": "update_terrain_decal", "decal_id": info.path.id ?? 0, "material_key": item.key])
        case .spline:
            await setRoad(info, road: true, material: item.key)
        case .mainRoute, .altRoute:
            break
        }
    }

    func setRoad(_ info: PathInfo, road: Bool? = nil, shape: RoadShape? = nil, material: String? = nil) async {
        var body: [String: any Sendable] = [
            "cmd": "set_spline_road", "spline_id": info.path.id ?? 0, "road": road ?? info.road,
            "conformation": (shape ?? info.conformation ?? .cutAndFill).rawValue
        ]
        if let key = material ?? info.materialKey { body["material_key"] = key }
        await edit(body)
    }

    /// Actions that need to know the ground of the running game.
    func runOnGround(_ op: String, _ fields: [String: any Sendable]) async {
        guard liveStatus?.connected == true else {
            errorBanner = "Start the game first. This needs the ground of the running track."
            return
        }
        do {
            let reply = try await pointer.link.run(op, fields)
            note(reply.sync)
            await refreshActiveScene()
            if let message = reply.message { showStatusToast(message) }
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    // MARK: Race

    func checkTrack() async {
        do {
            tools.issues = try await pointer.link.run("check_track").issues
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    /// Moves the camera to look down at a place on the track.
    func jump(to spot: [Float]) {
        guard spot.count == 3 else { return }
        let back: Float = 22
        freecamPose.pitch = -0.6
        freecamPose.pos = [
            spot[0] - sin(freecamPose.yaw) * back, spot[1] + back * 0.7, spot[2] - cos(freecamPose.yaw) * back
        ]
        cameraSyncToken &+= 1
        streamFreecamPose(freecamPose)
    }

    /// Takes over what the last mouse action did to the line. True when a click chose no line in
    /// Scene Edit, so that it may choose an object instead.
    func adopt(_ reply: CanvasReply, clicked: Bool) -> Bool {
        guard let mode = activeScene?.mode, tools.racePart == nil, mode != .terrainPaint, mode != .foliagePaint else { return false }
        if reply.path != nil { tools.starting = nil }
        tools.path = reply.path ?? (tools.starting == nil ? nil : tools.path)
        tools.point = reply.point
        tools.drawing = reply.drawing && tools.starting == nil
        return clicked && mode == .sceneEdit && tools.path == nil && !tools.isDrawing
    }
}
