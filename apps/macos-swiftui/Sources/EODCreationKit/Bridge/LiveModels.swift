import Foundation

enum SimMode: String, CaseIterable, Codable, Sendable, Identifiable {
    case editLive = "edit_live"
    case editPaused = "edit_paused"
    case drive = "drive"

    var id: String { rawValue }

    var title: String {
        switch self {
        case .editLive: "Scene View (Live)"
        case .editPaused: "Scene View (Paused)"
        case .drive: "Game View (Drive)"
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
    let stderrTail: [String]
    let lastError: String?

    enum CodingKeys: String, CodingKey {
        case connected, crashed, port, surface, fps
        case processRunning = "process_running"
        case exitCode = "exit_code"
        case simMode = "sim_mode"
        case eodBinary = "eod_binary"
        case frameTimeMs = "frame_time_ms"
        case rendererBackend = "renderer_backend"
        case mapName = "map_name"
        case stderrTail = "stderr_tail"
        case lastError = "last_error"
    }
}
