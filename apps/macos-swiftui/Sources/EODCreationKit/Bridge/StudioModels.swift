import Foundation

struct FfiEnvelope<T: Decodable & Sendable>: Decodable, Sendable {
    let ok: Bool
    let data: T?
    let error: String?
}

struct RetailInstallStatus: Decodable, Sendable, Equatable {
    let discDir: String?
    let discValid: Bool
    let eodBinary: String?
    let cacheDir: String
    let trkCount: Int
    let carCount: Int
    let resCount: Int

    enum CodingKeys: String, CodingKey {
        case discDir = "disc_dir"
        case discValid = "disc_valid"
        case eodBinary = "eod_binary"
        case cacheDir = "cache_dir"
        case trkCount = "trk_count"
        case carCount = "car_count"
        case resCount = "res_count"
    }
}

struct CatalogSummary: Decodable, Sendable, Equatable {
    let indexed: Bool
    let archivesScanned: Int
    let templatesCount: Int
    let objectsCount: Int
    let materialsCount: Int
    let texturesCount: Int
    let decalsCount: Int
    let objectCategories: [String]
    let elapsedMs: Double

    enum CodingKeys: String, CodingKey {
        case indexed
        case archivesScanned = "archives_scanned"
        case templatesCount = "templates_count"
        case objectsCount = "objects_count"
        case materialsCount = "materials_count"
        case texturesCount = "textures_count"
        case decalsCount = "decals_count"
        case objectCategories = "object_categories"
        case elapsedMs = "elapsed_ms"
    }
}

struct RetailTrackTemplate: Decodable, Sendable, Identifiable, Hashable {
    var id: String { stem }
    let stem: String
    let displayName: String
    let archiveRel: String
    let sha256: String
    let hasScene: Bool
    let hasCollision: Bool
    let hasAiRoutes: Bool
    let modelCount: Int
    let textureCount: Int

    enum CodingKeys: String, CodingKey {
        case stem
        case displayName = "display_name"
        case archiveRel = "archive_rel"
        case sha256
        case hasScene = "has_scene"
        case hasCollision = "has_collision"
        case hasAiRoutes = "has_ai_routes"
        case modelCount = "model_count"
        case textureCount = "texture_count"
    }
}

enum AssetTab: String, CaseIterable, Codable, Sendable, Identifiable {
    case objects
    case materials
    case textures
    case decals

    var id: String { rawValue }

    var title: String {
        switch self {
        case .objects: "Objects"
        case .materials: "Materials"
        case .textures: "Textures"
        case .decals: "Decals"
        }
    }

    var systemImage: String {
        switch self {
        case .objects: "cube.transparent"
        case .materials: "circle.lefthalf.filled"
        case .textures: "photo.on.rectangle"
        case .decals: "sparkles.rectangle.stack"
        }
    }
}

struct AssetSearchItem: Decodable, Sendable, Identifiable, Hashable {
    var id: String { key }
    let tab: AssetTab
    let key: String
    let name: String
    let category: String
    let archiveRel: String
    let detail: String
    let thumbArchiveRel: String?
    let thumbMember: String?

    enum CodingKeys: String, CodingKey {
        case tab, key, name, category, detail
        case archiveRel = "archive_rel"
        case thumbArchiveRel = "thumb_archive_rel"
        case thumbMember = "thumb_member"
    }
}

struct AssetSearchResult: Decodable, Sendable, Equatable {
    let tab: AssetTab
    let totalInTab: Int
    let matchedCount: Int
    let items: [AssetSearchItem]

    enum CodingKeys: String, CodingKey {
        case tab, items
        case totalInTab = "total_in_tab"
        case matchedCount = "matched_count"
    }
}

struct ProjectCardSummary: Decodable, Sendable, Identifiable, Hashable {
    var id: String { bundleDir }
    let bundleDir: String
    let name: String
    let slug: String
    let description: String
    let author: String
    let version: String
    let trackCount: Int
    let activeTrackId: String?

    enum CodingKeys: String, CodingKey {
        case name, slug, description, author, version
        case bundleDir = "bundle_dir"
        case trackCount = "track_count"
        case activeTrackId = "active_track_id"
    }
}

struct CommandOutcome: Decodable, Sendable {
    let message: String
    let bundleDir: String?
    let dirty: Bool

    enum CodingKeys: String, CodingKey {
        case message, dirty
        case bundleDir = "bundle_dir"
    }
}

struct RetailStatusPayload: Decodable, Sendable { let status: RetailInstallStatus }
struct CatalogSummaryPayload: Decodable, Sendable { let summary: CatalogSummary }
struct TemplatesPayload: Decodable, Sendable { let templates: [RetailTrackTemplate] }
struct AssetsPayload: Decodable, Sendable { let result: AssetSearchResult }
struct ProjectsPayload: Decodable, Sendable {
    let projectsDir: String
    let projects: [ProjectCardSummary]
    enum CodingKeys: String, CodingKey {
        case projects
        case projectsDir = "projects_dir"
    }
}
struct ThumbnailPayload: Decodable, Sendable {
    let pngPath: String
    enum CodingKeys: String, CodingKey { case pngPath = "png_path" }
}

enum TrackOriginSpec: Sendable {
    case blank(preset: String)
    case template(environment: String, route: String, copyPlacedObjects: Bool, copyFoliagePaint: Bool)

    func toJsonObject() -> [String: Any] {
        switch self {
        case .blank(let preset):
            return [
                "kind": "blank",
                "initial_ground_plane": ["preset": preset]
            ]
        case .template(let env, let route, let copyPlaced, let copyFoliage):
            return [
                "kind": "template",
                "environment": env,
                "route": route,
                "copy_placed_objects": copyPlaced,
                "copy_foliage_paint": copyFoliage
            ]
        }
    }
}
