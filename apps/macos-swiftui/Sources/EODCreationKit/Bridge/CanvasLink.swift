import CEodFfi
import Foundation

/// What lies under the cursor in the running game.
struct CanvasTarget: Decodable, Sendable, Equatable {
    let entityId: UInt64?
    let name: String?
    let pos: [Float]
    let isGround: Bool

    enum CodingKeys: String, CodingKey {
        case name, pos
        case entityId = "entity_id"
        case isGround = "is_ground"
    }
}

/// The game's own camera, so the editor starts from the same picture.
struct CanvasCamera: Decodable, Sendable, Equatable {
    let pos: [Float]
    let yaw: Float
    let pitch: Float
    let fovDeg: Float
    let aspect: Float

    enum CodingKeys: String, CodingKey {
        case pos, yaw, pitch, aspect
        case fovDeg = "fov_deg"
    }
}

struct CanvasReply: Decodable, Sendable, Equatable {
    let target: CanvasTarget?
    let grabId: UInt64?
    let carSlot: UInt32?
    let pos: [Float]?
    let camera: CanvasCamera?
    let sync: DeltaSyncReport?
    /// A brush stroke or a point of a line is in the mouse's hand.
    let toolHeld: Bool
    let path: PathRef?
    let point: Int?
    let drawing: Bool
    /// The handle of the selected object under the cursor.
    let handle: Int?
    let issues: [TrackIssue]
    let message: String?

    enum CodingKeys: String, CodingKey {
        case target, pos, camera, sync, path, point, drawing, handle, issues, message
        case toolHeld = "tool_held"
        case grabId = "grab_id"
        case carSlot = "car_slot"
    }
}

/// Sends Scene View mouse actions to Rust on their own queue. Each one waits for the game's next
/// picture, which must hold up neither the main thread nor the rest of the app.
/// ledger: WF2-VIEW-01
final class CanvasLink: Sendable {
    private let client: StudioClient
    private let queue = DispatchQueue(label: "com.eod.creation-kit.canvas", qos: .userInteractive)

    init(client: StudioClient) {
        self.client = client
    }

    func run(_ op: String, _ fields: [String: any Sendable] = [:]) async throws -> CanvasReply {
        var body = fields
        body["op"] = op
        let json = String(decoding: try JSONSerialization.data(withJSONObject: body), as: UTF8.self)
        return try await withCheckedThrowingContinuation { done in
            queue.async { [client] in
                done.resume(with: Result { try Self.call(client, json) })
            }
        }
    }

    private static func call(_ client: StudioClient, _ json: String) throws -> CanvasReply {
        guard let ptr = json.withCString({ eod_studio_canvas_json(client.handle, $0) }) else {
            throw StudioClientError.bridgeError("The editor core did not answer")
        }
        defer { eod_string_free(ptr) }
        let reply = try JSONDecoder().decode(FfiEnvelope<CanvasReply>.self, from: Data(String(cString: ptr).utf8))
        if reply.ok, let data = reply.data { return data }
        throw StudioClientError.bridgeError(reply.error ?? "Unknown editor error")
    }
}
