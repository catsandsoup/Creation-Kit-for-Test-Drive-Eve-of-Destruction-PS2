import Foundation

/// ledger: EOD-LIVE-MP-01
enum LobbyStage: String, Decodable, Sendable {
    case opening, waiting, racing, failed
}

struct LobbyPlayer: Decodable, Sendable, Equatable {
    let name: String
    let me: Bool
    let host: Bool
    let ready: Bool
    let pingMs: Int
    let waitsForNextRace: Bool
    /// Missing when their game cannot show edits.
    let editsShown: UInt32?
    let editsRefused: UInt32

    enum CodingKeys: String, CodingKey {
        case name, me, host, ready
        case pingMs = "ping_ms"
        case waitsForNextRace = "waits_for_next_race"
        case editsShown = "edits_shown"
        case editsRefused = "edits_refused"
    }

    func note(edits: UInt32, hosting: Bool) -> String {
        if host { return "Director" }
        if waitsForNextRace { return "Joins the next race" }
        guard hosting else { return ready ? "Ready" : "Getting ready" }
        guard let shown = editsShown else { return "Needs a newer game to see edits" }
        if editsRefused > 0 { return "Misses \(editsRefused) edits" }
        if shown < edits { return "Receiving edits, \(Int(shown) * 100 / Int(edits)) %" }
        return pingMs > 0 ? "\(pingMs) ms" : (ready ? "Ready" : "Getting ready")
    }
}

struct LobbyStatus: Decodable, Sendable, Equatable {
    let stage: LobbyStage
    let hosting: Bool
    let code: String
    let inviteLink: String
    let track: String
    let canStart: Bool
    let edits: UInt32
    let players: [LobbyPlayer]
    let message: String

    enum CodingKeys: String, CodingKey {
        case stage, hosting, code, track, edits, players, message
        case inviteLink = "invite_link"
        case canStart = "can_start"
    }
}
