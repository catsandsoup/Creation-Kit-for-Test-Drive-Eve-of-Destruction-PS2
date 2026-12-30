import Foundation

enum SimMode: String, CaseIterable, Codable, Sendable, Identifiable {
    case editLive = "edit_live"
    case editPaused = "edit_paused"
    case drive = "drive"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .editLive: "Scene View (Running)"
        case .editPaused: "Scene View (Paused)"
        case .drive: "Game View"
        }
    }

    var systemImage: String {
        switch self {
        case .editLive: "view.3d"
        case .editPaused: "pause.circle"
        case .drive: "steeringwheel"
        }
    }
}

struct ViewportSurfaceDescriptor: Decodable, Sendable, Equatable {
    let backend: String
    let iosurfaceId: UInt32?
    let frameStreamPath: String?
    let width: UInt32
    let height: UInt32

    enum CodingKeys: String, CodingKey {
        case backend, width, height
        case iosurfaceId = "iosurface_id"
        case frameStreamPath = "frame_stream_path"
    }
}

struct LiveCarState: Decodable, Sendable, Equatable, Identifiable {
    let slot: UInt32
    let pos: [Float]
    let vel: [Float]
    let damage: Float
    let wrecked: Bool
    let human: Bool
    var id: UInt32 { slot }
}

struct DeltaSyncReport: Decodable, Sendable, Equatable {
    let appliedCount: Int
    let failedCount: Int
    let elapsedMs: Float
    /// Why the game refused, in plain words.
    let problems: [String]
    /// The game has no track on screen yet; send the whole scene again.
    let trackLoading: Bool

    enum CodingKeys: String, CodingKey {
        case appliedCount = "applied_count"
        case problems
        case trackLoading = "track_loading"
        case failedCount = "failed_count"
        case elapsedMs = "elapsed_ms"
    }
}

struct LiveSessionStatus: Decodable, Sendable, Equatable {
    let connected: Bool
    let processRunning: Bool
    let crashed: Bool
    let exitCode: Int32?
    let simMode: SimMode
    let port: UInt16
    let eodBinary: String?
    let surface: ViewportSurfaceDescriptor
    let fps: Float
    let frameTimeMs: Float
    let rendererBackend: String
    let mapName: String
    let cameraPos: [Float]?
    let stderrTail: [String]
    let lastError: String?
    /// The online lobby the game is in, if any.
    let lobby: LobbyStatus?

    enum CodingKeys: String, CodingKey {
        case connected, crashed, port, surface, fps, lobby
        case processRunning = "process_running"
        case exitCode = "exit_code"
        case simMode = "sim_mode"
        case eodBinary = "eod_binary"
        case frameTimeMs = "frame_time_ms"
        case rendererBackend = "renderer_backend"
        case mapName = "map_name"
        case cameraPos = "camera_pos"
        case stderrTail = "stderr_tail"
        case lastError = "last_error"
    }
}
