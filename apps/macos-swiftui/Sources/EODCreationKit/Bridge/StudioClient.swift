import AppKit
import CEodFfi
import Foundation

enum StudioClientError: LocalizedError, Sendable {
    case bridgeError(String)
    case decodingError(String)

    var errorDescription: String? {
        switch self {
        case .bridgeError(let msg): msg
        case .decodingError(let msg): msg
        }
    }
}

/// Swift 6 actor isolating all Rust `eod-ffi` calls off the main thread.
actor StudioClient {
    nonisolated(unsafe) let handle: OpaquePointer

    init() {
        guard let ptr = eod_studio_new() else {
            fatalError("Failed to allocate Rust StudioHandle")
        }
        self.handle = ptr
        // Otherwise the game would keep running in the background with no window.
        NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification, object: nil, queue: nil
        ) { [weak self] _ in self?.stopGameBeforeQuitting() }
    }

    deinit {
        eod_studio_free(handle)
    }

    func detectRetail() throws -> RetailInstallStatus {
        let payload: RetailStatusPayload = try callQuery(["query": "detect_retail"])
        return payload.status
    }

    func catalogSummary() throws -> CatalogSummary {
        let payload: CatalogSummaryPayload = try callQuery(["query": "catalog_summary"])
        return payload.summary
    }

    func listTemplates() throws -> [RetailTrackTemplate] {
        let payload: TemplatesPayload = try callQuery(["query": "list_templates"])
        return payload.templates
    }

    func queryAssets(
        tab: AssetTab,
        search: String,
        category: String?,
        limit: Int = 240
    ) throws -> AssetSearchResult {
        var q: [String: Any] = ["tab": tab.rawValue, "limit": limit]
        if !search.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            q["search"] = search
        }
        if let cat = category, !cat.isEmpty {
            q["category"] = cat
        }
        let payload: AssetsPayload = try callQuery([
            "query": "query_assets",
            "asset_query": q
        ])
        return payload.result
    }

    func listProjects() throws -> (projectsDir: String, projects: [ProjectCardSummary]) {
        let payload: ProjectsPayload = try callQuery(["query": "list_projects"])
        return (payload.projectsDir, payload.projects)
    }

    private static let pictureQueue = DispatchQueue(label: "com.eod.creation-kit.pictures", qos: .utility)

    /// Objects are drawn whole with their textures on. The first one from an archive takes a
    /// moment, so pictures wait in their own line and never hold up editing.
    nonisolated func assetPicture(_ item: AssetSearchItem) async -> String? {
        let query: [String: String]
        if item.tab == .objects {
            query = ["query": "object_thumbnail", "archive_rel": item.archiveRel, "key": item.key]
        } else if let archive = item.thumbArchiveRel, let member = item.thumbMember {
            query = ["query": "texture_thumbnail", "archive_rel": archive, "member": member]
        } else {
            return nil
        }
        guard let json = try? JSONEncoder().encode(query) else { return nil }
        return await withCheckedContinuation { done in
            Self.pictureQueue.async { [self] in
                let answer = String(decoding: json, as: UTF8.self).withCString { eod_studio_query_json(handle, $0) }
                guard let answer else { return done.resume(returning: nil) }
                defer { eod_string_free(answer) }
                let reply = try? JSONDecoder().decode(
                    FfiEnvelope<ThumbnailPayload>.self, from: Data(String(cString: answer).utf8)
                )
                done.resume(returning: reply?.data?.pngPath)
            }
        }
    }

    func indexRetailAssets() throws -> CommandOutcome {
        try callDispatch(["cmd": "index_retail_assets"])
    }

    func createProject(
        parentDir: String,
        projectName: String,
        description: String,
        author: String,
        version: String,
        firstTrackName: String,
        gameMode: String,
        weather: String,
        origin: TrackOriginSpec
    ) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "create_project",
            "parent_dir": parentDir,
            "project_name": projectName,
            "description": description,
            "author": author,
            "version": version,
            "first_track_name": firstTrackName,
            "game_mode": gameMode,
            "weather": weather,
            "origin": origin.toJsonObject()
        ])
    }

    func openProject(bundleDir: String) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "open_project",
            "bundle_dir": bundleDir
        ])
    }

    func removeProjectToTrash(bundleDir: String) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "remove_project_to_trash",
            "bundle_dir": bundleDir
        ])
    }

    func activeSceneSnapshot() throws -> ActiveSceneSnapshot {
        let payload: SceneSnapshotPayload = try callQuery(["query": "active_scene_snapshot"])
        return payload.snapshot
    }

    func setTrackEditMode(_ mode: TrackEditMode) throws -> CommandOutcome {
        try callDispatch(["cmd": "set_track_edit_mode", "mode": mode.rawValue])
    }

    func spawnEntity(
        name: String,
        kind: EntityKind,
        layer: EntityLayer,
        assetKey: String?,
        transform: [Float]
    ) throws -> CommandOutcome {
        var body: [String: Any] = [
            "cmd": "spawn_entity",
            "name": name,
            "kind": kind.rawValue,
            "layer": layer.rawValue,
            "transform": transform
        ]
        if let assetKey { body["asset_key"] = assetKey }
        return try callDispatch(body)
    }

    func setEntityTransform(entityId: UInt64, transform: [Float]) throws -> CommandOutcome {
        try callDispatch([
            "cmd": "set_entity_transform",
            "entity_id": entityId,
            "transform": transform
        ])
    }

    func updateEntityMeta(
        entityId: UInt64,
        name: String? = nil,
        visible: Bool? = nil,
        frozen: Bool? = nil,
        layer: EntityLayer? = nil
    ) throws -> CommandOutcome {
        var body: [String: Any] = ["cmd": "update_entity_meta", "entity_id": entityId]
        if let name { body["name"] = name }
        if let visible { body["visible"] = visible }
        if let frozen { body["frozen"] = frozen }
        if let layer { body["layer"] = layer.rawValue }
        return try callDispatch(body)
    }

    func duplicateEntity(entityId: UInt64) throws -> CommandOutcome {
        try callDispatch(["cmd": "duplicate_entity", "entity_id": entityId])
    }

    func copyEntity(entityId: UInt64) throws -> CommandOutcome {
        try callDispatch(["cmd": "copy_entity", "entity_id": entityId])
    }

    func cutEntity(entityId: UInt64) throws -> CommandOutcome {
        try callDispatch(["cmd": "cut_entity", "entity_id": entityId])
    }

    func pasteEntity(position: [Float]?) throws -> CommandOutcome {
        var body: [String: Any] = ["cmd": "paste_entity"]
        if let position { body["position"] = position }
        return try callDispatch(body)
    }

    func deleteEntity(entityId: UInt64) throws -> CommandOutcome {
        try callDispatch(["cmd": "delete_entity", "entity_id": entityId])
    }

    func cleanChaos() throws -> CommandOutcome {
        try callDispatch(["cmd": "clean_chaos"])
    }

    func saveCurrentMode() throws -> CommandOutcome {
        try callDispatch(["cmd": "save_current_mode"])
    }

    func saveAll() throws -> CommandOutcome {
        try callDispatch(["cmd": "save_all"])
    }

    func undo() throws -> CommandOutcome {
        try callDispatch(["cmd": "undo"])
    }

    func redo() throws -> CommandOutcome {
        try callDispatch(["cmd": "redo"])
    }

    func liveConnectOrLaunch() throws -> LiveSessionStatus {
        try callLive(["op": "connect_or_launch"])
    }

    func liveRelaunchAndResync() throws -> LiveSessionStatus {
        try callLive(["op": "relaunch_and_resync"])
    }

    func liveSetSimMode(_ mode: SimMode) throws -> LiveSessionStatus {
        try callLive(["op": "set_sim_mode", "mode": mode.rawValue])
    }

    func livePollStatus() throws -> LiveSessionStatus {
        try callLive(["op": "poll_status"])
    }

    /// For quitting: the app is about to end, so this waits instead of going through the actor.
    nonisolated func stopGameBeforeQuitting() {
        if let answer = "{\"do\":\"stop\"}".withCString({ eod_studio_agent_json(handle, $0) }) {
            eod_string_free(answer)
        }
        if let answer = "{\"op\":\"stop\"}".withCString({ eod_studio_live_json(handle, $0) }) {
            eod_string_free(answer)
        }
    }

    func liveLobby(_ request: [String: any Sendable]) throws -> LiveSessionStatus {
        try callLive(["op": "lobby", "request": request])
    }

    func liveStop() throws -> LiveSessionStatus {
        try callLive(["op": "stop"])
    }

    func callLive(_ body: [String: Any]) throws -> LiveSessionStatus {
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

    private func callQuery<T: Decodable & Sendable>(_ body: [String: Any]) throws -> T {
        let data = try JSONSerialization.data(withJSONObject: body)
        let jsonStr = String(decoding: data, as: UTF8.self)
        let rawResp = jsonStr.withCString { cstr -> String in
            guard let ptr = eod_studio_query_json(handle, cstr) else {
                return "{\"ok\":false,\"error\":\"null response\"}"
            }
            defer { eod_string_free(ptr) }
            return String(cString: ptr)
        }
        return try decodeEnvelope(rawResp)
    }

    func callDispatch(_ body: [String: Any]) throws -> CommandOutcome {
        let data = try JSONSerialization.data(withJSONObject: body)
        let jsonStr = String(decoding: data, as: UTF8.self)
        let rawResp = jsonStr.withCString { cstr -> String in
            guard let ptr = eod_studio_dispatch_json(handle, cstr) else {
                return "{\"ok\":false,\"error\":\"null response\"}"
            }
            defer { eod_string_free(ptr) }
            return String(cString: ptr)
        }
        return try decodeEnvelope(rawResp)
    }

    func decodeEnvelope<T: Decodable & Sendable>(_ raw: String) throws -> T {
        guard let data = raw.data(using: .utf8) else {
            throw StudioClientError.decodingError("Invalid UTF-8 from Rust core")
        }
        let env = try JSONDecoder().decode(FfiEnvelope<T>.self, from: data)
        if env.ok, let val = env.data {
            return val
        }
        throw StudioClientError.bridgeError(env.error ?? "Unknown Rust bridge error")
    }
}
