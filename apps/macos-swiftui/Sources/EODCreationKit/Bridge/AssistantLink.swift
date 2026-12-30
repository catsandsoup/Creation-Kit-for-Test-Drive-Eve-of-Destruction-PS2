import CEodFfi
import Foundation

/// ledger: PLAT-AGENT-01
enum AssistantProvider: String, Codable, Sendable, CaseIterable, Identifiable {
    case claude = "claude_code"
    case codex
    case antigravity

    var id: String { rawValue }
    var name: String {
        switch self {
        case .claude: "Claude"
        case .codex: "Codex"
        case .antigravity: "Antigravity"
        }
    }
}

struct AssistantApp: Decodable, Sendable, Equatable {
    let provider: AssistantProvider
    /// On this computer.
    let found: Bool
    /// Can answer in this window.
    let chatsHere: Bool
    /// Its own settings have the editor's tools.
    let connected: Bool

    enum CodingKeys: String, CodingKey {
        case provider, found, connected
        case chatsHere = "chats_here"
    }
}

struct ChatItem: Decodable, Sendable, Equatable, Identifiable {
    enum Who: String, Decodable, Sendable {
        case person, assistant, action, problem
        case failedAction = "failed_action"
    }

    let id: UInt64
    let who: Who
    let text: String
}

struct AssistantStatus: Decodable, Sendable {
    let busy: Bool
    let version: UInt64
    /// Missing when nothing changed.
    let items: [ChatItem]?
    let providers: [AssistantApp]?
    let undoable: UInt64
    let message: String?
}

/// Talks to the assistant in Rust on its own queue, since stopping one can take a moment.
final class AssistantLink: Sendable {
    private let client: StudioClient
    private let queue = DispatchQueue(label: "com.eod.creation-kit.assistant", qos: .userInitiated)

    init(client: StudioClient) {
        self.client = client
    }

    func run(_ action: String, _ fields: [String: any Sendable] = [:]) async throws -> AssistantStatus {
        var body = fields
        body["do"] = action
        let json = String(decoding: try JSONSerialization.data(withJSONObject: body), as: UTF8.self)
        return try await withCheckedThrowingContinuation { done in
            queue.async { [client] in
                done.resume(with: Result { try Self.call(client, json) })
            }
        }
    }

    private static func call(_ client: StudioClient, _ json: String) throws -> AssistantStatus {
        guard let ptr = json.withCString({ eod_studio_agent_json(client.handle, $0) }) else {
            throw StudioClientError.bridgeError("The editor core did not answer")
        }
        defer { eod_string_free(ptr) }
        let reply = try JSONDecoder().decode(FfiEnvelope<AssistantStatus>.self, from: Data(String(cString: ptr).utf8))
        if reply.ok, let data = reply.data { return data }
        throw StudioClientError.bridgeError(reply.error ?? "Unknown editor error")
    }
}
