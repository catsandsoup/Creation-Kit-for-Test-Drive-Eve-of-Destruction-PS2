import Foundation

/// One line of the track: a marking, a spline or a race route.
struct PathRef: Codable, Sendable, Hashable {
    enum Kind: String, Codable, Sendable {
        case decal, spline
        case mainRoute = "main_route"
        case altRoute = "alt_route"
    }

    let kind: Kind
    var id: UInt64?
    var index: Int?

    var body: [String: any Sendable] {
        var out: [String: any Sendable] = ["kind": kind.rawValue]
        if let id { out["id"] = id }
        if let index { out["index"] = index }
        return out
    }

    var isRoute: Bool { kind == .mainRoute || kind == .altRoute }
}

/// How a road meets the ground.
enum RoadShape: String, Codable, CaseIterable, Sendable, Identifiable {
    case cutAndFill = "cut_and_fill"
    case embankment, bridge, tunnel

    var id: String { rawValue }

    var title: String {
        switch self {
        case .cutAndFill: "Cut and Fill"
        case .embankment: "Embankment"
        case .bridge: "Bridge"
        case .tunnel: "Tunnel"
        }
    }
}

struct PathInfo: Decodable, Sendable, Equatable, Identifiable {
    let path: PathRef
    let name: String
    let points: Int
    let closed: Bool
    let lengthM: Float
    let widthM: Float
    let outerM: Float?
    let materialKey: String?
    let road: Bool
    let conformation: RoadShape?
    let priority: Int
    let visible: Bool

    var id: PathRef { path }

    enum CodingKeys: String, CodingKey {
        case path, name, points, closed, road, conformation, priority, visible
        case lengthM = "length_m"
        case widthM = "width_m"
        case outerM = "outer_m"
        case materialKey = "material_key"
    }
}

struct NavObstacle: Decodable, Sendable, Equatable, Identifiable {
    let id: UInt64
    let pos: [Float]
}

struct NavInfo: Decodable, Sendable, Equatable {
    let startIndex: Int
    let checkpoints: [Int]
    let pitPoint: [Float]?
    let obstacles: [NavObstacle]

    enum CodingKeys: String, CodingKey {
        case checkpoints, obstacles
        case startIndex = "start_index"
        case pitPoint = "pit_point"
    }
}

/// Something Track Check found, and where.
struct TrackIssue: Decodable, Sendable, Equatable {
    let severity: String
    let message: String
    let location: [Float]
}
