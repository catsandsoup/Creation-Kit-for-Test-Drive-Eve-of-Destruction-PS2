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
    nonisolated(unsafe) private let handle: OpaquePointer

    init() {
        guard let ptr = eod_studio_new() else {
            fatalError("Failed to allocate Rust StudioHandle")
        }
        self.handle = ptr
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

    func textureThumbnail(archiveRel: String, member: String) throws -> String {
        let payload: ThumbnailPayload = try callQuery([
            "query": "texture_thumbnail",
            "archive_rel": archiveRel,
            "member": member
        ])
        return payload.pngPath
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

    private func callDispatch(_ body: [String: Any]) throws -> CommandOutcome {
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

    private func decodeEnvelope<T: Decodable & Sendable>(_ raw: String) throws -> T {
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
